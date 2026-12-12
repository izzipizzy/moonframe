// SPDX-License-Identifier: GPL-3.0-or-later
//! File responses can seek. Live URLs use Sonora's station decoder. For HLS,
//! give it a continuous byte stream, following the playlist only while playing.
use anyhow::{Context as _, Result, bail, ensure};
use music::TrackId;
use reqwest::{Client, Url};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

#[derive(Default)]
pub struct Input {
    file: Option<tempfile::NamedTempFile>,
    task: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for Input {
    fn drop(&mut self) {
        if let Some(handle) = &self.task {
            handle.abort();
        }
    }
}
impl Input {
    pub async fn open(source: &mut TrackId) -> Result<Self> {
        let mut input = Self::default();
        let Some(address) = source.station() else {
            return Ok(input);
        };
        let url = crate::catalog::address(address)?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
            .build()?;
        if url.path().to_lowercase().ends_with(".m3u8") {
            let listener = TcpListener::bind("127.0.0.1:0").await?;
            let path = format!("/{:032x}.aac", fastrand::u128(..));
            *source = TrackId::Station(format!("http://{}{path}", listener.local_addr()?));
            input.task = Some(tokio::spawn(async move {
                let _ = hls(listener, path, client, url).await;
            }));
        } else if let Some((_, extension)) = url.path().rsplit_once('.')
            && matches!(
                extension.to_lowercase().as_str(),
                "wav" | "mp3" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "aiff" | "mp4"
            )
        {
            let mut response = client.get(url.clone()).send().await?.error_for_status()?;
            if response
                .content_length()
                .is_some_and(|len| (1..=64 * 1024 * 1024).contains(&len))
            {
                let file = tempfile::Builder::new()
                    .suffix(&format!(".{extension}"))
                    .tempfile()?;
                let mut out = tokio::fs::File::from_std(file.reopen()?);
                while let Some(chunk) = response.chunk().await? {
                    out.write_all(&chunk).await?;
                }
                out.flush().await?;
                *source = TrackId::Local(file.path().to_owned());
                input.file = Some(file);
            }
        }
        Ok(input)
    }
}

async fn read(client: &Client, url: &Url, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        matches!(url.scheme(), "http" | "https"),
        "Unsupported stream protocol"
    );
    let mut data = vec![];
    let mut response = client.get(url.clone()).send().await?.error_for_status()?;
    while let Some(chunk) = response.chunk().await? {
        ensure!(data.len() + chunk.len() <= limit, "Oversize HLS response");
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
async fn hls(listener: TcpListener, path: String, client: Client, mut url: Url) -> Result<()> {
    let (mut socket, _) = listener.accept().await?;
    let mut lines = BufReader::new(&mut socket).lines();
    let request = lines.next_line().await?.context("No request")?;
    ensure!(
        request.split_whitespace().nth(1) == Some(&path),
        "Unknown stream"
    );
    while let Some(line) = lines.next_line().await? {
        if line.is_empty() {
            break;
        }
    }
    let mut last = None;
    let mut level = 0;
    let mut header = false;
    loop {
        let listing = String::from_utf8(read(&client, &url, 1024 * 1024).await?)?;
        ensure!(listing.starts_with("#EXTM3U"), "Missing playlist");
        let audio = listing
            .lines()
            .filter_map(|line| line.strip_prefix("#EXT-X-MEDIA:"))
            .find_map(|part| {
                let fields = music::hls::attributes(part);
                if !fields.iter().any(|(k, v)| k == "TYPE" && v == "AUDIO") {
                    return None;
                }
                fields.into_iter().find(|(k, _)| k == "URI").map(|(_, v)| v)
            });
        let segments: Vec<_> = listing
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        if listing.contains("#EXT-X-STREAM-INF:") {
            level += 1;
            ensure!(level <= 4, "HLS nesting");
            url = url.join(
                audio
                    .as_deref()
                    .or_else(|| segments.first().copied())
                    .context("Missing variant")?,
            )?;
            continue;
        }
        ensure!(
            !listing.contains("#EXT-X-KEY:")
                && !listing.contains("#EXT-X-BYTERANGE")
                && !listing.contains("#EXT-X-MAP"),
            "Unsupported HLS format"
        );
        let seq = listing
            .lines()
            .find_map(|s| {
                s.strip_prefix("#EXT-X-MEDIA-SEQUENCE:")?
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or_default();
        let ended = listing.contains("#EXT-X-ENDLIST");
        let first = if ended || last.is_some() {
            0
        } else {
            segments.len().saturating_sub(3)
        };
        for (i, item) in segments.iter().enumerate().skip(first) {
            let index = seq.saturating_add(i as u64);
            if last.is_some_and(|n| index <= n) {
                continue;
            }
            let data = read(&client, &url.join(item)?, 16 * 1024 * 1024).await?;
            let bytes = if data.first() == Some(&0x47) && data.len() % 188 == 0 {
                audio_packets(&data)?
            } else {
                data
            };
            if !header {
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: audio/aac\r\nConnection: close\r\n\r\n",
                    )
                    .await?;
                header = true;
            }
            socket.write_all(&bytes).await?;
            last = Some(index);
        }
        if ended {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

// Select the first MPEG audio PES stream and discard adaptation and PES headers.
fn audio_packets(data: &[u8]) -> Result<Vec<u8>> {
    let mut selected = None;
    let mut audio = vec![];
    for packet in data.as_chunks::<188>().0 {
        let [0x47, b1, b2, b3, rest @ ..] = packet else {
            bail!("Bad transport packet")
        };
        if b3 & 0x10 == 0 {
            continue;
        }
        let pid = (u16::from(*b1 & 0x1f) << 8) | u16::from(*b2);
        let mut body: &[u8] = rest;
        if b3 & 0x20 != 0 {
            let Some((&n, tail)) = rest.split_first() else {
                continue;
            };
            body = tail
                .get(usize::from(n)..)
                .context("Invalid adaptation field")?;
        }
        if b1 & 0x40 != 0 {
            let [0, 0, 1, 0xc0..=0xdf, _, _, _, _, n, tail @ ..] = body else {
                continue;
            };
            selected.get_or_insert(pid);
            body = tail.get(usize::from(*n)..).context("Invalid PES packet")?;
        }
        if selected == Some(pid) {
            audio.extend_from_slice(body);
        }
    }
    ensure!(!audio.is_empty(), "No audio in the transport stream");
    Ok(audio)
}
