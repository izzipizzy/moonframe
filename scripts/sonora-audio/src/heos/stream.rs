// SPDX-License-Identifier: GPL-3.0-or-later
//! Advertise the WAV only once the decoder has supplied audio. A missed
//! request can be repeated without re-opening the provider or losing samples.
use crate::heos::Control;
use anyhow::{Context as _, Result, bail};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio::time::timeout;

const ATTEMPTS: usize = 3;
const FETCH_WINDOW: Duration = Duration::from_secs(6);
const RESPONSE: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";

async fn request(socket: &mut TcpStream, path: &str, first: &[u8]) -> Result<bool> {
    let mut lines = BufReader::new(&mut *socket).lines();
    let line = lines.next_line().await?.context("Missing request")?;
    let mut fields = line.split_whitespace();
    let method = fields.next();
    if !matches!(method, Some("HEAD" | "GET")) || fields.next() != Some(path) {
        return Ok(false);
    }
    while let Some(line) = lines.next_line().await? {
        if line.is_empty() {
            break;
        }
    }
    socket.write_all(RESPONSE).await?;
    if method == Some("HEAD") {
        return Ok(false);
    }
    socket.write_all(&crate::audio::wave(0x7fff0000)).await?;
    socket.write_all(first).await?;
    Ok(true)
}

async fn accept(
    listener: &TcpListener,
    ip: Ipv4Addr,
    path: &str,
    first: &[u8],
) -> Result<TcpStream> {
    loop {
        let (mut socket, peer) = listener.accept().await?;
        if peer.ip() != ip {
            continue;
        }
        // A HEAD or interrupted probe doesn't consume the stream.
        if matches!(
            timeout(Duration::from_secs(2), request(&mut socket, path, first)).await,
            Ok(Ok(true))
        ) {
            return Ok(socket);
        }
    }
}

async fn open(
    ip: Ipv4Addr,
    serial: u64,
    first: &[u8],
    control: &mpsc::UnboundedSender<Control>,
    window: Duration,
) -> Result<TcpStream> {
    let route = UdpSocket::bind("0.0.0.0:0").await?;
    route.connect((ip, 1255)).await?;
    let local = route.local_addr()?.ip();
    for _ in 0..ATTEMPTS {
        let listener = TcpListener::bind((local, 0)).await?;
        let path = format!("/{:032x}.wav", fastrand::u128(..));
        let url = format!("http://{}{path}", listener.local_addr()?);
        control.send(Control::Stream(serial, url.clone()))?;
        if let Ok(result) = timeout(window, accept(&listener, ip, &path, first)).await {
            let socket = result?;
            control.send(Control::Opened(url))?;
            return Ok(socket);
        }
    }
    bail!("Receiver never requested the WAV")
}

pub(super) async fn serve(
    ip: Ipv4Addr,
    serial: u64,
    mut audio: mpsc::Receiver<Vec<u8>>,
    control: mpsc::UnboundedSender<Control>,
) -> Result<()> {
    let Some(first) = audio.recv().await else {
        return Ok(());
    };
    let mut socket = open(ip, serial, &first, &control, FETCH_WINDOW).await?;
    let period = Duration::from_millis(20);
    let mut clock = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while let Some(block) = audio.recv().await {
        clock.tick().await;
        timeout(Duration::from_secs(5), socket.write_all(&block)).await??;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::heos::{
        Control,
        stream::{ATTEMPTS, open, serve},
    };
    use std::net::Ipv4Addr;
    use std::time::Duration;
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn no_address_is_sent_without_audio() {
        let (tx, rx) = mpsc::channel(1);
        let (control, mut events) = mpsc::unbounded_channel();
        drop(tx);
        serve(Ipv4Addr::LOCALHOST, 5, rx, control).await.unwrap();
        assert!(events.recv().await.is_none());
    }

    #[tokio::test]
    async fn missed_fetch_renews_url_and_preserves_first_audio_after_head() {
        let (control, mut events) = mpsc::unbounded_channel();
        let samples = b"\x01\x00\x02\x00";
        let task = tokio::spawn(open_for_test(control, samples));
        let Some(Control::Stream(7, old)) = events.recv().await else {
            panic!("Missing first address")
        };
        let Some(Control::Stream(7, new)) = events.recv().await else {
            panic!("Missing retry")
        };
        assert_ne!(old, new);
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert!(client.get(old).send().await.is_err());
        let head = client.head(&new).send().await.unwrap();
        assert_eq!(head.headers()["content-type"], "audio/wav");
        let bytes = client
            .get(&new)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert!(bytes.starts_with(b"RIFF"));
        assert_eq!(&bytes[44..], samples);
        assert!(matches!(events.recv().await,Some(Control::Opened(url)) if url==new));
        task.await.unwrap();
    }

    async fn open_for_test(control: mpsc::UnboundedSender<Control>, samples: &[u8]) {
        let _socket = open(
            Ipv4Addr::LOCALHOST,
            7,
            samples,
            &control,
            Duration::from_millis(500),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn retries_are_bounded_if_no_receiver_connects() {
        let (control, mut events) = mpsc::unbounded_channel();
        assert!(
            open(
                Ipv4Addr::LOCALHOST,
                9,
                b"audio",
                &control,
                Duration::from_millis(10)
            )
            .await
            .is_err()
        );
        drop(control);
        let mut urls = std::collections::HashSet::new();
        while let Some(action) = events.recv().await {
            let Control::Stream(9, url) = action else {
                panic!("Unexpected startup event")
            };
            assert!(urls.insert(url));
        }
        assert_eq!(urls.len(), ATTEMPTS);
    }
}
