//! Bounded parallel thumbnail engine for Cabinet.
//!
//! Decodes, orients, and downsamples provider-validated local images off the UI
//! thread into a private versioned disk cache readable by `ui.image`. All calls
//! on [`Engine`] (including [`Drop`]) are non-blocking.

// keep-sorted start
mod cache;
mod decode;
mod safe_open;
mod scheduler;
#[cfg(test)]
mod tests;
// keep-sorted end

pub use decode::is_supported_extension;

use {
    scheduler::Scheduler,
    std::{path::PathBuf, thread},
};

/// Canonical pixel size buckets (`64 / 128 / 256 / 512 / 1024`).
const BUCKETS: [u32; 5] = [64, 128, 256, 512, 1024];

/// Default in-memory LRU budget (128 MiB).
pub const DEFAULT_MAX_MEMORY_BYTES: usize = 128 * 1024 * 1024;
/// Default private on-disk cache budget (256 MiB).
pub const DEFAULT_MAX_DISK_BYTES: u64 = 256 * 1024 * 1024;
/// Default concurrent in-flight decoded RGBA budget (64 MiB).
pub const DEFAULT_MAX_INFLIGHT_BYTES: usize = 64 * 1024 * 1024;
/// Default maximum source file size accepted for decoding (64 MiB).
pub const DEFAULT_MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
/// Default maximum source image pixel count (64 MP).
pub const DEFAULT_MAX_SOURCE_PIXELS: u64 = 64_000_000;

/// Configuration for [`Engine::with_config`].
#[derive(Clone, Debug)]
pub struct Config {
    pub workers: usize,
    pub cache_dir: PathBuf,
    pub max_memory_bytes: usize,
    pub max_disk_bytes: u64,
    pub max_inflight_bytes: usize,
    pub max_source_bytes: u64,
    pub max_source_pixels: u64,
    pub persist: bool,
}

impl Config {
    pub fn new(workers: usize, cache_dir: PathBuf) -> Self {
        Self {
            workers: workers.max(1),
            cache_dir,
            max_memory_bytes: DEFAULT_MAX_MEMORY_BYTES,
            max_disk_bytes: DEFAULT_MAX_DISK_BYTES,
            max_inflight_bytes: DEFAULT_MAX_INFLIGHT_BYTES,
            max_source_bytes: DEFAULT_MAX_SOURCE_BYTES,
            max_source_pixels: DEFAULT_MAX_SOURCE_PIXELS,
            persist: true,
        }
    }
}

/// Snapshot of scheduler and cache counters for telemetry and benchmarks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub epoch: u64,
    pub queued: usize,
    pub in_flight: usize,
    pub ready: usize,
    pub completed: u64,
    pub cache_hits_mem: u64,
    pub cache_hits_disk: u64,
    pub decoded: u64,
    pub canceled: u64,
    pub failed: u64,
    pub unsupported: u64,
    pub mem_bytes: usize,
    pub disk_bytes: u64,
    pub inflight_bytes: usize,
}

/// Recommended worker count: `max(1, min(available_parallelism - 1, 6))`.
pub fn default_workers() -> usize {
    let cores = thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(2);
    cores.saturating_sub(1).clamp(1, 6)
}

/// Snap a requested pixel dimension into a canonical cache bucket.
pub fn bucket_for(size: u32) -> u32 {
    for &bucket in &BUCKETS {
        if size <= bucket {
            return bucket;
        }
    }
    BUCKETS[BUCKETS.len() - 1]
}

/// Bounded parallel thumbnail engine.
///
/// All methods (including [`Drop`]) are non-blocking.
pub struct Engine {
    scheduler: Scheduler,
}

impl Engine {
    /// Start a thumbnail engine with `workers` background threads, persistent
    /// private cache at `cache`, and a completion callback `notify` invoked
    /// off-thread whenever one or more live items become ready.
    pub fn new(workers: usize, cache: PathBuf, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_config(Config::new(workers, cache), notify)
    }

    /// Start a thumbnail engine with explicit memory, disk, and decode limits.
    pub fn with_config(config: Config, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            scheduler: Scheduler::new(config, notify),
        }
    }

    /// Replace the live viewport demand set in priority order (index 0 = highest).
    ///
    /// Deduplicates requests, cancels items that left the viewport, serves
    /// cached hits immediately, and wakes background workers.
    pub fn replace(&self, demand: Vec<(PathBuf, u32)>) {
        self.scheduler.replace(demand);
    }

    /// Return `(input_path, requested_size, cache_file_path)` for all currently
    /// ready items in the live demand set, in priority order.
    pub fn ready(&self) -> Vec<(PathBuf, u32, PathBuf)> {
        self.scheduler.ready()
    }

    /// Snapshot current scheduler and cache counters.
    pub fn stats(&self) -> Stats {
        self.scheduler.stats()
    }

    /// Clear in-memory and negative caches immediately and purge the disk cache
    /// off-thread.
    pub fn clear_cache(&self) {
        self.scheduler.clear_cache();
    }
}
