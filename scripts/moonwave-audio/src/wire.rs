// SPDX-License-Identifier: GPL-3.0-or-later
//! Bounded reads for receiver replies and audio stream requests.
use anyhow::{Result, ensure};
use ring::rand::{SecureRandom as _, SystemRandom};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};

const LINE_BYTES: usize = 16 * 1024;
const REQUEST_BYTES: u64 = 16 * 1024;

pub(crate) fn stream_path(extension: &str) -> Result<String> {
    let mut bytes = [0; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Cannot generate a stream address"))?;
    Ok(format!("/{:032x}.{extension}", u128::from_be_bytes(bytes)))
}

// The control loop can cancel this read when a command arrives. read_until
// leaves partial bytes in the caller's buffer, so charge them on every retry.
pub(crate) async fn line(
    reader: &mut (impl AsyncBufRead + Unpin),
    partial: &mut Vec<u8>,
) -> Result<String> {
    reader
        .take(LINE_BYTES.saturating_sub(partial.len()) as u64)
        .read_until(b'\n', partial)
        .await?;
    ensure!(partial.pop() == Some(b'\n'), "Missing or oversized line");
    if partial.last() == Some(&b'\r') {
        partial.pop();
    }
    Ok(String::from_utf8(std::mem::take(partial))?)
}

#[derive(PartialEq, Debug)]
pub(crate) enum Method {
    Get,
    Head,
}

pub(crate) async fn request(socket: impl AsyncRead + Unpin, path: &str) -> Result<Method> {
    let mut reader = BufReader::new(socket.take(REQUEST_BYTES));
    let mut partial = Vec::new();
    let request = line(&mut reader, &mut partial).await?;
    let mut fields = request.split_whitespace();
    let method = match fields.next() {
        Some("GET") => Method::Get,
        Some("HEAD") => Method::Head,
        _ => anyhow::bail!("Unsupported request"),
    };
    ensure!(fields.next() == Some(path), "Unknown stream");
    while !line(&mut reader, &mut partial).await?.is_empty() {}
    Ok(method)
}

#[cfg(test)]
mod tests {
    use crate::wire::{LINE_BYTES, Method, REQUEST_BYTES, line, request};
    use tokio::io::{AsyncWriteExt, BufReader};

    #[tokio::test]
    async fn line_limit_survives_interrupted_reads() {
        let (mut writer, reader) = tokio::io::duplex(LINE_BYTES * 2);
        let mut reader = BufReader::new(reader);
        let mut partial = Vec::new();
        writer.write_all(b"part").await.unwrap();
        tokio::select! {
            biased;
            _ = line(&mut reader, &mut partial) => panic!("Missing delimiter"),
            () = std::future::ready(()) => {}
        }
        assert_eq!(partial, b"part");
        writer.write_all(&vec![b'x'; LINE_BYTES]).await.unwrap();
        writer.write_all(b"\n").await.unwrap();
        assert!(line(&mut reader, &mut partial).await.is_err());
        assert!(partial.len() <= LINE_BYTES);
    }

    #[tokio::test]
    async fn receiver_reads_complete_lines_only() {
        let input = format!("{}\r\nnext\ntruncated", "a".repeat(LINE_BYTES - 2));
        let mut reader = input.as_bytes();
        let mut partial = Vec::new();
        assert_eq!(
            line(&mut reader, &mut partial).await.unwrap().len(),
            LINE_BYTES - 2
        );
        assert_eq!(line(&mut reader, &mut partial).await.unwrap(), "next");
        assert!(line(&mut reader, &mut partial).await.is_err());
    }

    #[tokio::test]
    async fn request_requires_complete_headers_within_total_limit() {
        let valid = b"GET /track HTTP/1.1\r\nHost: local\r\n\r\n";
        assert_eq!(request(&valid[..], "/track").await.unwrap(), Method::Get);
        assert!(request(&valid[..], "/other").await.is_err());
        assert!(request(&valid[..valid.len() - 2], "/track").await.is_err());
        let many = format!(
            "GET /track HTTP/1.1\r\n{}\r\n",
            "X: y\r\n".repeat(REQUEST_BYTES as usize / 6)
        );
        assert!(request(many.as_bytes(), "/track").await.is_err());
        let huge = format!(
            "GET /track HTTP/1.1\r\nX: {}\r\n\r\n",
            "x".repeat(LINE_BYTES)
        );
        assert!(request(huge.as_bytes(), "/track").await.is_err());
    }
}
