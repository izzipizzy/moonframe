//! Versioned private on-disk cache and bounded in-memory LRU index.
//!
//! Disk files live under `<cache_dir>/v1/<sha256>.png` with user-only
//! permissions (`0o700` dir, `0o600` files) and are written atomically via a
//! unique temp file + rename so `ui.image` never observes partial writes.

use {
    super::safe_open::FileStamp,
    sha2::{Digest as _, Sha256},
    std::{
        collections::HashMap,
        fs::{self, File},
        io::{self, Read as _, Write as _},
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
        time::SystemTime,
    },
};

const CACHE_SCHEMA: &str = "v1";
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
/// Maximum thumbnail file size accepted from disk cache (16 MiB).
const MAX_CACHED_THUMB_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum number of negative-cache entries retained in memory.
const MAX_NEGATIVE_ENTRIES: usize = 4_096;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// In-memory entry for one ready `(path, bucket)` thumbnail.
#[derive(Clone, Debug)]
pub(super) struct MemEntry {
    pub(super) stamp: FileStamp,
    pub(super) cache_path: PathBuf,
    pub(super) byte_cost: usize,
    pub(super) last_used: u64,
}

/// Bounded in-memory index of ready thumbnails and negative-cached failures.
#[derive(Default)]
pub(super) struct MemoryIndex {
    entries: HashMap<(PathBuf, u32), MemEntry>,
    negative: HashMap<(PathBuf, FileStamp), u64>,
    bytes: usize,
    clock: u64,
}

impl MemoryIndex {
    pub(super) fn get_fresh(
        &mut self,
        path: &Path,
        bucket: u32,
        stamp: FileStamp,
    ) -> Option<PathBuf> {
        let key = (path.to_path_buf(), bucket);
        let tick = self.next_tick();
        if let Some(entry) = self.entries.get_mut(&key)
            && entry.stamp == stamp
            && entry.cache_path.is_file()
        {
            entry.last_used = tick;
            return Some(entry.cache_path.clone());
        }
        None
    }

    pub(super) fn peek_cached(&self, path: &Path, bucket: u32) -> Option<&MemEntry> {
        self.entries.get(&(path.to_path_buf(), bucket))
    }

    pub(super) fn insert(
        &mut self,
        path: PathBuf,
        bucket: u32,
        stamp: FileStamp,
        cache_path: PathBuf,
        byte_cost: usize,
        max_bytes: usize,
    ) {
        let tick = self.next_tick();
        let key = (path, bucket);
        if let Some(prev) = self.entries.insert(key, MemEntry {
            stamp,
            cache_path,
            byte_cost,
            last_used: tick,
        }) {
            self.bytes = self.bytes.saturating_sub(prev.byte_cost);
        }
        self.bytes = self.bytes.saturating_add(byte_cost);
        self.evict_over(max_bytes);
    }

    pub(super) fn is_negative(&self, path: &Path, stamp: FileStamp) -> bool {
        self.negative.contains_key(&(path.to_path_buf(), stamp))
    }

    pub(super) fn mark_negative(&mut self, path: PathBuf, stamp: FileStamp) {
        let tick = self.next_tick();
        self.negative.insert((path, stamp), tick);
        if self.negative.len() > MAX_NEGATIVE_ENTRIES {
            // Drop oldest quarter to amortize eviction.
            let mut items: Vec<_> = self.negative.iter().map(|(k, &t)| (t, k.clone())).collect();
            items.sort_unstable_by_key(|(t, _)| *t);
            let drop_count = items.len() / 4;
            for (_, k) in items.into_iter().take(drop_count) {
                self.negative.remove(&k);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.negative.clear();
        self.bytes = 0;
    }

    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }

    fn evict_over(&mut self, max_bytes: usize) {
        if self.bytes <= max_bytes || self.entries.len() <= 1 {
            return;
        }
        let mut order: Vec<_> = self
            .entries
            .iter()
            .map(|(k, v)| (v.last_used, k.clone()))
            .collect();
        order.sort_unstable_by_key(|(t, _)| *t);
        for (_, key) in order {
            if self.bytes <= max_bytes || self.entries.len() <= 1 {
                break;
            }
            if let Some(removed) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(removed.byte_cost);
            }
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(1);
        self.clock
    }
}

/// Versioned private on-disk cache handle.
#[derive(Clone, Debug)]
pub(super) struct DiskCache {
    root: PathBuf,
    max_bytes: u64,
    persist: bool,
}

impl DiskCache {
    pub(super) fn new(base_dir: PathBuf, max_bytes: u64, persist: bool) -> Self {
        Self {
            root: base_dir.join(CACHE_SCHEMA),
            max_bytes,
            persist,
        }
    }

    /// Compute the opaque versioned cache path for `(path, stamp, bucket)`.
    pub(super) fn entry_path(&self, path: &Path, stamp: FileStamp, bucket: u32) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(CACHE_SCHEMA.as_bytes());
        hasher.update(b"\0");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            hasher.update(path.as_os_str().as_bytes());
        }
        #[cfg(not(unix))]
        {
            hasher.update(path.to_string_lossy().as_bytes());
        }
        hasher.update(b"\0");
        hasher.update(stamp.dev.to_le_bytes());
        hasher.update(stamp.ino.to_le_bytes());
        hasher.update(stamp.len.to_le_bytes());
        hasher.update(stamp.mtime_secs.to_le_bytes());
        hasher.update(stamp.mtime_nanos.to_le_bytes());
        hasher.update(stamp.ctime_secs.to_le_bytes());
        hasher.update(stamp.ctime_nanos.to_le_bytes());
        hasher.update(bucket.to_le_bytes());
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(68);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(hex, "{b:02x}");
        }
        hex.push_str(".png");
        self.root.join(hex)
    }

    /// Look up a cached PNG on disk and verify it is a valid, non-corrupt regular file.
    /// Removes corrupt entries automatically so the caller can re-decode.
    pub(super) fn lookup(&self, path: &Path, stamp: FileStamp, bucket: u32) -> Option<PathBuf> {
        if !self.persist {
            return None;
        }
        let target = self.entry_path(path, stamp, bucket);
        if validate_png_file(&target) {
            Some(target)
        } else {
            let _ = fs::remove_file(&target);
            None
        }
    }

    /// Atomically write PNG bytes to the cache with private `0o600` permissions.
    /// Returns the final cache path and the bytes written.
    pub(super) fn store(
        &self,
        path: &Path,
        stamp: FileStamp,
        bucket: u32,
        png_bytes: &[u8],
    ) -> io::Result<PathBuf> {
        ensure_private_dir(&self.root)?;
        let target = self.entry_path(path, stamp, bucket);
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp = self.root.join(format!(".tmp-{}-{seq}", std::process::id()));

        let mut file = create_private_file(&temp)?;
        if let Err(err) = file.write_all(png_bytes).and_then(|()| file.flush()) {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(err);
        }
        drop(file);

        if let Err(err) = fs::rename(&temp, &target) {
            let _ = fs::remove_file(&temp);
            return Err(err);
        }
        Ok(target)
    }

    /// Evict oldest-mtime files when the disk cache exceeds `max_bytes`.
    /// Returns the remaining total disk bytes.
    pub(super) fn evict_if_needed(&self) -> u64 {
        let Ok(read) = fs::read_dir(&self.root) else {
            return 0;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let mut total: u64 = 0;
        for entry in read.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".tmp-"))
            {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let len = meta.len();
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total = total.saturating_add(len);
            files.push((mtime, len, path));
        }

        if total <= self.max_bytes {
            return total;
        }
        files.sort_unstable_by_key(|(mtime, ..)| *mtime);
        for (_, len, path) in files {
            if total <= self.max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
            }
        }
        total
    }

    /// Remove all cached thumbnail files from disk.
    pub(super) fn purge(&self) {
        let Ok(read) = fs::read_dir(&self.root) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn validate_png_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink()
        || !meta.is_file()
        || meta.len() < PNG_MAGIC.len() as u64
        || meta.len() > MAX_CACHED_THUMB_BYTES
    {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 8];
    file.read_exact(&mut header).is_ok() && &header == PNG_MAGIC
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(dir)?;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(path)
}
