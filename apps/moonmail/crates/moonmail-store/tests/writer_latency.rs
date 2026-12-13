//! Run in a separate integration test binary so the other archive tests
//! cannot add filesystem contention to the four writers under measurement.

use {
    moonmail_core::MailRepository,
    moonmail_mime::StalwartParser,
    moonmail_store::{Archive, ArchiveWriter, FileBlobs, IncomingMessage, StoredMime},
    std::{
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU64, Ordering},
        },
        time::{Duration, Instant},
    },
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn four_low_writers_never_starve_high_priority_writes_or_produce_sqlite_busy() -> Result {
    let dir = tempfile::tempdir()?;
    let writer = ArchiveWriter::start(dir.path())?;
    let handle = writer.handle();
    let inbox = handle.write_high(|archive| archive.mailbox("me@example.org", "INBOX"))?;

    // Seed one interactive target message.
    let parser = StalwartParser::default();
    let blobs = FileBlobs::new(dir.path());
    let stored = StoredMime::prepare(
        &parser,
        &blobs,
        b"From: Alice <alice@example.org>\r\nTo: me@example.org\r\nSubject: Interactive\r\n\r\nTarget",
    )?;
    let target = handle.write_high(move |archive| {
        archive.ingest_stored_with_keywords(
            IncomingMessage {
                account: "me@example.org",
                mailbox: inbox,
                origin: "interactive-target",
                epoch: 1,
                uid: None,
                seen: false,
                starred: false,
                received_at: 1_700_000_000,
                raw: stored,
            },
            &[],
        )
    })?;

    // Pre-prepare payloads off-writer so the 4 low threads truly saturate the
    // ArchiveWriter low queue with back-to-back SQLite commits rather than
    // spending their time in macOS APFS fsync barriers for blob creation.
    let mut prepared_batches: Vec<Vec<(String, StoredMime)>> = (0..4)
        .map(|worker_id| {
            (0..200u64)
                .map(|seq| {
                    let raw = format!(
                        "From: Sync <sync-{worker_id}@example.org>\r\nTo: me@example.org\r\nSubject: Batch {worker_id}-{seq}\r\n\r\nSynthetic payload"
                    );
                    // Reuse a single pre-stored blob content via an in-memory BlobStore
                    // so StoredMime::prepare runs full MIME parsing without 4x APFS fsyncs.
                    struct MemBlobs;
                    impl moonmail_core::BlobStore for MemBlobs {
                        type Error = moonmail_store::BlobError;
                        fn put(&self, bytes: &[u8]) -> std::result::Result<String, Self::Error> {
                            Ok(moonmail_store::content_digest(bytes))
                        }
                        fn get(&self, _: &str) -> std::result::Result<Vec<u8>, Self::Error> {
                            Err(moonmail_store::BlobError::ExternalMissing)
                        }
                    }
                    let stored = StoredMime::prepare(&parser, &MemBlobs, raw.as_bytes())?;
                    Ok((format!("low-{worker_id}-{seq}"), stored))
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;

    let stop = Arc::new(AtomicBool::new(false));
    let low_commits = Arc::new(AtomicU64::new(0));
    let mut low_workers = Vec::new();
    for (worker_id, items) in prepared_batches.drain(..).enumerate() {
        let handle = handle.clone();
        let stop = stop.clone();
        let low_commits = low_commits.clone();
        low_workers.push(std::thread::spawn(
            move || -> std::result::Result<(), String> {
                for (seq, (origin, stored)) in items.into_iter().enumerate() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    handle
                        .write_low(move |archive| {
                            archive.ingest_stored_with_keywords(
                                IncomingMessage {
                                    account: "me@example.org",
                                    mailbox: inbox,
                                    origin: &origin,
                                    epoch: 1,
                                    uid: None,
                                    seen: false,
                                    starred: false,
                                    received_at: 1_700_000_000 + (worker_id * 1000 + seq) as i64,
                                    raw: stored,
                                },
                                &[],
                            )
                        })
                        .map_err(|e| e.to_string())?;
                    low_commits.fetch_add(1, Ordering::Relaxed);
                }
                Ok(())
            },
        ));
    }

    // Let low writers saturate the queue briefly.
    while low_commits.load(Ordering::Relaxed) < 8 {
        std::thread::sleep(Duration::from_millis(2));
    }

    let reader = Archive::open_read_only(dir.path())?;
    let mut latencies = Vec::with_capacity(100);
    for i in 0..100usize {
        let flagged = i % 2 == 0;
        let start = Instant::now();
        handle.write_high(move |archive| archive.set_flag(target, "flagged", flagged))?;
        let elapsed = start.elapsed();
        latencies.push(elapsed);
        // Read-your-own-writes immediately visible on a read-only handle.
        assert_eq!(reader.detail(target)?.summary.starred, flagged);
        std::thread::sleep(Duration::from_millis(2));
    }

    stop.store(true, Ordering::Release);
    for worker in low_workers {
        worker
            .join()
            .map_err(|_| "low writer thread panicked")?
            .map_err(|e| format!("low writer failed: {e}"))?;
    }

    latencies.sort_unstable();
    let p99_index = ((latencies.len() as f64) * 0.99).floor() as usize - 1;
    let p99 = latencies[p99_index.min(latencies.len() - 1)];
    assert!(
        p99 < Duration::from_millis(25),
        "write_high p99 latency {p99:?} exceeded 25 ms under 4 saturating low writers (all: {latencies:?})"
    );
    assert!(low_commits.load(Ordering::Relaxed) >= 8);
    writer.shutdown();
    Ok(())
}
