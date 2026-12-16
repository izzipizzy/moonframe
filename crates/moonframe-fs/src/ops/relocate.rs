//! A cross-device move cannot atomically rename the source. Remember exactly
//! what was copied and never recursively remove a tree that could have grown.
use {
    crate::ops::transfer::publish_copy,
    std::{
        fs, io,
        path::{Path, PathBuf},
        time::SystemTime,
    },
};

#[derive(PartialEq)]
struct Stamp {
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    kind: fs::FileType,
    len: u64,
    modified: SystemTime,
}

impl Stamp {
    fn read(path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        let meta = fs::symlink_metadata(path)?;
        Ok(Self {
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
            kind: meta.file_type(),
            len: meta.len(),
            modified: meta.modified()?,
        })
    }
}

fn collect(
    path: &Path,
    entries: &mut Vec<(PathBuf, Stamp)>,
    meter: &mut crate::operations::Meter,
) -> io::Result<()> {
    meter.advance(0)?;
    let stamp = Stamp::read(path)?;
    if stamp.kind.is_dir() {
        for item in fs::read_dir(path)? {
            collect(&item?.path(), entries, meter)?;
        }
    }
    entries.push((path.to_owned(), stamp));
    Ok(())
}

fn cleanup(src: &Path, target: &Path, entries: &[(PathBuf, Stamp)]) -> io::Result<()> {
    // Validate the entire batch before removing the first source.
    for (path, expected) in entries {
        let relative = path.strip_prefix(src).map_err(io::Error::other)?;
        let dst = if path == src {
            target.to_owned()
        } else {
            target.join(relative)
        };
        let copied = fs::symlink_metadata(&dst)?;
        if Stamp::read(path)? != *expected
            || copied.file_type() != expected.kind
            || (expected.kind.is_file() && copied.len() != expected.len)
            || (expected.kind.is_symlink() && fs::read_link(&dst)? != fs::read_link(path)?)
        {
            return Err(io::Error::other(format!(
                "item changed: {}",
                path.display()
            )));
        }
    }
    for (path, stamp) in entries {
        if stamp.kind.is_dir() {
            // An entry added during cleanup makes this fail without deleting it.
            fs::remove_dir(path)?;
        } else {
            if Stamp::read(path)? != *stamp {
                return Err(io::Error::other(format!(
                    "item changed: {}",
                    path.display()
                )));
            }
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

pub(super) fn copy_then_remove(src: &Path, target: &Path) -> Result<(), String> {
    relocate(src, target, &mut crate::operations::Meter::default())
}

pub(super) fn relocate(
    src: &Path,
    target: &Path,
    meter: &mut crate::operations::Meter,
) -> Result<(), String> {
    let mut entries = Vec::new();
    collect(src, &mut entries, meter).map_err(|e| format!("inspect {}: {e}", src.display()))?;
    publish_copy(src, target, meter).map_err(|e| format!("move {}: {e}", src.display()))?;
    cleanup(src, target, &entries).map_err(|e| {
        format!(
            "Copy kept at {}. Could not finish removing {}: {e}",
            target.display(),
            src.display()
        )
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use {
        crate::ops::{
            copy_recursive,
            relocate::{cleanup, collect},
        },
        std::fs,
    };

    #[test]
    fn changed_source_keeps_both_trees() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("source");
        let dst = root.path().join("destination");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("one"), b"old").unwrap();
        let mut entries = Vec::new();
        collect(&src, &mut entries, &mut crate::operations::Meter::default()).unwrap();
        copy_recursive(&src, &dst).unwrap();
        fs::write(src.join("one"), b"new bytes").unwrap();
        fs::write(src.join("late"), b"arrived").unwrap();
        assert!(cleanup(&src, &dst, &entries).is_err());
        assert_eq!(fs::read(src.join("one")).unwrap(), b"new bytes");
        assert!(src.join("late").is_file());
        assert_eq!(fs::read(dst.join("one")).unwrap(), b"old");
    }
}
