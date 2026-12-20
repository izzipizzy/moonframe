//! Progressive directory discovery. Phase one reads names, file types and
//! inodes only (no stat), so a cold folder shows rows at once; phase two fills
//! metadata in place and reports progress at doubling sizes.

#[cfg(not(windows))]
use crate::dir::has_hidden_flag;
use {
    crate::dir::{Entry, kind_label},
    std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    },
};

/// Listings up to this size are published once, complete.
pub(crate) const FIRST_BATCH: usize = 512;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScanStats {
    pub entries: usize,
    /// Until the provisional rows were ready.
    pub first: Duration,
    pub total: Duration,
}

#[cfg(unix)]
fn identity(dev: u64, item: &fs::DirEntry) -> u64 {
    use std::os::unix::fs::DirEntryExt as _;
    mix(dev, item.ino())
}
#[cfg(not(unix))]
fn identity(_: u64, _: &fs::DirEntry) -> u64 {
    0
}

#[cfg(unix)]
fn device(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    fs::metadata(path).map(|m| m.dev()).unwrap_or(0)
}
#[cfg(not(unix))]
fn device(_: &Path) -> u64 {
    0
}

#[cfg(unix)]
fn mix(dev: u64, ino: u64) -> u64 {
    (ino ^ dev.rotate_left(40)).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
}

fn provisional(item: &fs::DirEntry, dev: u64) -> Entry {
    let name = item.file_name().to_string_lossy().into_owned();
    let ty = item.file_type().ok();
    let symlink = ty.is_some_and(|t| t.is_symlink());
    let dir = ty.is_some_and(|t| t.is_dir());
    let path = item.path();
    let extension = if dir {
        None
    } else {
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
    };
    Entry {
        id: identity(dev, item),
        born: 0,
        #[cfg(all(feature = "desktop", unix))]
        stamp: None,
        provisional: true,
        package: false,
        folded: name.to_lowercase(),
        hidden: name.starts_with('.'),
        kind: kind_label(dir, symlink, extension.as_deref()),
        path: path.to_string_lossy().into_owned(),
        name,
        dir,
        symlink,
        extension,
        size: None,
        modified: None,
    }
}

/// Fill size, date, hidden flag and the resolved kind of a provisional row.
#[cfg(windows)]
fn complete(entry: &mut Entry, package: Option<fn(&Path) -> bool>) {
    let path = Path::new(&entry.path);
    let (mut dir, symlink, mut size, mut modified) =
        match crate::identity::windows_metadata(path, &entry.name) {
            Some(meta) => {
                entry.id = meta.id;
                entry.born = meta.born;
                (meta.dir, meta.symlink, Some(meta.size), meta.modified)
            },
            // Keep inaccessible rows visible without guessing an identity.
            None => fs::symlink_metadata(path)
                .ok()
                .map_or((false, false, None, None), |meta| {
                    (
                        meta.is_dir(),
                        meta.file_type().is_symlink(),
                        Some(meta.len()),
                        meta.modified().ok(),
                    )
                }),
        };
    entry.hidden = entry.name.starts_with('.');
    entry.symlink = symlink;
    if symlink && let Ok(target) = fs::metadata(path) {
        dir = target.is_dir();
        size = Some(target.len());
        modified = target.modified().ok();
    }
    entry.package = !symlink && dir && package.is_some_and(|check| check(path));
    if entry.package {
        entry.kind = "Package".into();
        entry.dir = false;
        entry.modified = modified;
        entry.provisional = false;
        return;
    }
    entry.dir = dir;
    entry.size = if dir {
        None
    } else {
        size
    };
    if dir {
        entry.extension = None;
    }
    entry.modified = modified;
    entry.kind = kind_label(entry.dir, entry.symlink, entry.extension.as_deref());
    entry.provisional = false;
}

/// Fill size, date, hidden flag and the resolved kind of a provisional row.
#[cfg(not(windows))]
fn complete(entry: &mut Entry, package: Option<fn(&Path) -> bool>) {
    let path = Path::new(&entry.path);
    let sym_meta = fs::symlink_metadata(path).ok();
    entry.hidden = entry.name.starts_with('.') || has_hidden_flag(sym_meta.as_ref());
    entry.born = sym_meta
        .as_ref()
        .map_or(0, |meta| crate::identity::born(meta, &entry.name));
    entry.symlink = sym_meta
        .as_ref()
        .is_some_and(|m| m.file_type().is_symlink());
    let meta = if entry.symlink {
        fs::metadata(path).ok().or(sym_meta)
    } else {
        sym_meta
    };
    entry.package = !entry.symlink
        && meta.as_ref().is_some_and(|m| m.is_dir())
        && package.is_some_and(|check| check(path));
    if entry.package {
        entry.kind = "Package".into();
        entry.dir = false;
        entry.modified = meta.as_ref().and_then(|m| m.modified().ok());
        entry.provisional = false;
        return;
    }
    entry.dir = meta.as_ref().is_some_and(|m| m.is_dir());
    entry.size = if entry.dir {
        None
    } else {
        meta.as_ref().map(|m| m.len())
    };
    if entry.dir {
        entry.extension = None;
    }
    entry.modified = meta.as_ref().and_then(|m| m.modified().ok());
    #[cfg(all(feature = "desktop", unix))]
    if !entry.symlink
        && entry
            .extension
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        use std::os::unix::fs::MetadataExt as _;
        entry.stamp = meta
            .as_ref()
            .filter(|m| m.is_file() && entry.id == mix(m.dev(), m.ino()))
            .map(|m| Box::new(crate::offer::Stamp::new(m)));
    }
    entry.kind = kind_label(entry.dir, entry.symlink, entry.extension.as_deref());
    entry.provisional = false;
}

/// Read `path`. `emit(rows, false)` receives provisional/partial snapshots of
/// large folders; the complete rows are returned (publish them as the final
/// listing). Small folders never emit.
#[cfg(test)]
pub(crate) fn discover(
    path: &Path,
    cancelled: impl Fn() -> bool,
    emit: impl FnMut(Vec<Entry>, bool),
) -> std::io::Result<(Vec<Entry>, ScanStats)> {
    scan_with_packages(path, None, cancelled, emit)
}
pub(crate) fn scan_with_packages(
    path: &Path,
    package: Option<fn(&Path) -> bool>,
    cancelled: impl Fn() -> bool,
    mut emit: impl FnMut(Vec<Entry>, bool),
) -> std::io::Result<(Vec<Entry>, ScanStats)> {
    let start = Instant::now();
    let dev = device(path);
    let mut entries = Vec::new();
    for item in fs::read_dir(path)? {
        if cancelled() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        entries.push(provisional(&item?, dev));
    }
    let mut stats = ScanStats {
        entries: entries.len(),
        first: start.elapsed(),
        total: Duration::ZERO,
    };
    let large = entries.len() > FIRST_BATCH;
    if large {
        emit(entries.clone(), false);
    }
    let mut next = FIRST_BATCH;
    for i in 0..entries.len() {
        if cancelled() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        complete(&mut entries[i], package);
        if large && i + 1 == next && i + 1 < entries.len() {
            emit(entries.clone(), false);
            next *= 2;
        }
    }
    stats.total = start.elapsed();
    Ok((entries, stats))
}

#[cfg(test)]
#[path = "discover_tests.rs"]
mod tests;
