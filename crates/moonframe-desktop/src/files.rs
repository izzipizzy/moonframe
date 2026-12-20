//! Private files written whole or not at all, shared by drafts and sessions.
use {
    crate::Error,
    std::{
        fs::{self, File, OpenOptions},
        io::{self, Read, Write},
        path::{Path, PathBuf},
    },
};

/// Map an I/O failure to a stable code. Never carries the path.
pub(crate) fn code(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::PermissionDenied => Error::Denied,
        io::ErrorKind::AlreadyExists => Error::Conflict,
        io::ErrorKind::NotFound => Error::Stale,
        io::ErrorKind::WouldBlock => Error::Busy,
        _ => Error::Unavailable,
    }
}

/// A name beside `path` that nothing else picks. Short whatever the
/// document is called, so a long name can still be saved.
pub(crate) fn beside(path: &Path, suffix: &str) -> Result<PathBuf, Error> {
    path.file_name().ok_or(Error::Invalid)?;
    Ok(path.with_file_name(format!(".moonframe-{}.{suffix}", uuid::Uuid::new_v4())))
}

/// Open a regular file without following a link in its last component.
pub(crate) fn open(path: &Path) -> Result<Option<File>, Error> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => {},
        Ok(_) => return Err(Error::Denied),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(code(error)),
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(code(error)),
    };
    if !file.metadata().map_err(code)?.is_file() {
        return Err(Error::Denied);
    }
    Ok(Some(file))
}

pub(crate) fn read(file: &mut File, limit: usize) -> Result<Vec<u8>, Error> {
    let mut content = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut content)
        .map_err(code)?;
    if content.len() > limit {
        return Err(Error::TooLarge);
    }
    Ok(content)
}

/// A new file only this user can read.
pub(crate) fn create(path: &Path) -> Result<File, Error> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    private(&mut options);
    options.open(path).map_err(code)
}

fn private(_options: &mut OpenOptions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        _options.mode(0o600);
    }
}

/// Create the folder for this user only, if it is missing.
pub(crate) fn folder(path: &Path) -> Result<(), Error> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path).map_err(code)
}

/// The lock file at `path`, created when missing and never removed, so all
/// processes lock the same file. Dropping it unlocks.
pub(crate) fn lock_file(path: &Path, wait: bool) -> Result<File, Error> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    private(&mut options);
    let file = options.open(path).map_err(code)?;
    if wait {
        file.lock().map_err(code)?;
    } else {
        file.try_lock().map_err(|_| Error::Busy)?;
    }
    Ok(file)
}

/// Replace `path` through a temporary file, so a crash leaves one whole.
pub(crate) fn write(path: &Path, parts: &[&[u8]]) -> Result<(), Error> {
    let temp = beside(path, "tmp")?;
    let written = (|| {
        let mut file = create(&temp)?;
        for part in parts {
            file.write_all(part).map_err(code)?;
        }
        file.sync_all().map_err(code)?;
        fs::rename(&temp, path).map_err(code)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written?;
    sync_folder(path);
    Ok(())
}

/// Make a rename durable where folders can be synced. The content is whole
/// either way.
pub(crate) fn sync_folder(_path: &Path) {
    #[cfg(unix)]
    if let Some(Ok(folder)) = _path.parent().map(File::open) {
        let _ = folder.sync_all();
    }
}
