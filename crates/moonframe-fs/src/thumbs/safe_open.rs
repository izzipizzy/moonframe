//! Safe regular-file opens and freshness stamps for thumbnail sources.
//!
//! Never follows a swapped symlink (`O_NOFOLLOW`) and never blocks on a FIFO
//! or named pipe (`O_NONBLOCK`). Every opened descriptor is validated via
//! `fstat` (`File::metadata`) before any bytes are read.

use std::{
    fs::{self, File, Metadata},
    path::Path,
    time::UNIX_EPOCH,
};

/// File identity and modification stamp used for cache keying and freshness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct FileStamp {
    pub(super) dev: u64,
    pub(super) ino: u64,
    pub(super) len: u64,
    pub(super) mtime_secs: i64,
    pub(super) mtime_nanos: u32,
    pub(super) ctime_secs: i64,
    pub(super) ctime_nanos: u32,
}

impl FileStamp {
    pub(super) fn from_metadata(meta: &Metadata) -> Self {
        let (mtime_secs, mtime_nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or((0, 0), |d| (d.as_secs() as i64, d.subsec_nanos()));

        #[cfg(unix)]
        let (dev, ino, ctime_secs, ctime_nanos) = {
            use std::os::unix::fs::MetadataExt as _;
            (
                meta.dev(),
                meta.ino(),
                meta.ctime(),
                meta.ctime_nsec().clamp(0, 999_999_999) as u32,
            )
        };

        #[cfg(not(unix))]
        let (dev, ino, ctime_secs, ctime_nanos) = (0, 0, mtime_secs, mtime_nanos);

        Self {
            dev,
            ino,
            len: meta.len(),
            mtime_secs,
            mtime_nanos,
            ctime_secs,
            ctime_nanos,
        }
    }
}

/// Reasons a source file cannot be opened for thumbnail decoding.
#[derive(Debug)]
pub(super) enum OpenError {
    /// Missing, symlink, directory, special file (FIFO/socket/device), or empty.
    Unsupported,
    /// Exceeds the configured `max_source_bytes` limit.
    TooLarge,
    /// Transient or permission I/O error.
    Io,
}

/// Fast non-following metadata stat for freshness validation on cache lookup.
/// Returns `None` if the path does not exist, is a symlink, or is not a regular file.
pub(super) fn quick_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return None;
    }
    Some(FileStamp::from_metadata(&meta))
}

/// Safely open a regular file without following symlinks or blocking on FIFOs.
/// Validates `is_file()` and `len <= max_source_bytes` on the opened descriptor.
pub(super) fn open_regular_file(
    path: &Path,
    max_source_bytes: u64,
) -> Result<(File, FileStamp), OpenError> {
    let file = open_nofollow_nonblock(path)?;
    let meta = file.metadata().map_err(|_| OpenError::Io)?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(OpenError::Unsupported);
    }
    if meta.len() > max_source_bytes {
        return Err(OpenError::TooLarge);
    }
    Ok((file, FileStamp::from_metadata(&meta)))
}

#[cfg(unix)]
fn open_nofollow_nonblock(path: &Path) -> Result<File, OpenError> {
    use rustix::fs::{Mode, OFlags, open};

    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    match open(path, flags, Mode::empty()) {
        Ok(fd) => Ok(File::from(fd)),
        Err(err) => {
            // ELOOP = symlink rejected by O_NOFOLLOW; ENXIO/EOPNOTSUPP = special file.
            if err == rustix::io::Errno::LOOP
                || err == rustix::io::Errno::NXIO
                || err == rustix::io::Errno::ISDIR
                || err == rustix::io::Errno::OPNOTSUPP
            {
                Err(OpenError::Unsupported)
            } else {
                Err(OpenError::Io)
            }
        },
    }
}

#[cfg(not(unix))]
fn open_nofollow_nonblock(path: &Path) -> Result<File, OpenError> {
    let meta = fs::symlink_metadata(path).map_err(|_| OpenError::Io)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(OpenError::Unsupported);
    }
    File::open(path).map_err(|_| OpenError::Io)
}
