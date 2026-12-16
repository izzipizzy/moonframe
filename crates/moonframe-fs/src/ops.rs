//! Safe filesystem write operations for `moonframe-fs`: mkdir, rename,
//! duplicate, copy, move, and move-to-Trash.

// keep-sorted start
pub(crate) mod history;
#[cfg(target_os = "macos")]
mod macos;
mod relocate;
mod transfer;
// keep-sorted end

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

/// Reject empty names, `.`/`..`, or anything containing a path separator.
pub(crate) fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() || name == "." || name == ".." {
        return Err("invalid file name".to_owned());
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err("file name cannot contain path separators".to_owned());
    }
    Ok(name.to_owned())
}

/// Whether `path` already has any directory entry (including a dangling symlink).
fn entry_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Pick a non-colliding path in `dir` starting from `base_name`. Uses
/// `symlink_metadata` so dangling symlinks are never treated as free names.
pub(crate) fn unique_path(dir: &Path, base_name: &str) -> PathBuf {
    let candidate = dir.join(base_name);
    if !entry_exists(&candidate) {
        return candidate;
    }
    let path = Path::new(base_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(base_name);
    let ext = path.extension().and_then(|e| e.to_str());
    for n in 2..=9999 {
        let next = match ext {
            Some(ext) if !base_name.starts_with('.') => format!("{stem} {n}.{ext}"),
            _ => format!("{base_name} {n}"),
        };
        let p = dir.join(next);
        if !entry_exists(&p) {
            return p;
        }
    }
    dir.join(format!("{base_name}-copy"))
}

pub(crate) fn mkdir(parent: &Path, raw_name: Option<&str>) -> Result<PathBuf, String> {
    if !parent.is_dir() {
        return Err(format!("parent is not a folder: {}", parent.display()));
    }
    let name = match raw_name {
        Some(n) if !n.trim().is_empty() => validate_name(n)?,
        _ => "Untitled Folder".to_owned(),
    };
    let target = unique_path(parent, &name);
    fs::create_dir(&target).map_err(|e| format!("create folder {}: {e}", target.display()))?;
    Ok(target)
}

pub(crate) fn rename(path: &Path, raw_name: &str) -> Result<PathBuf, String> {
    if !entry_exists(path) {
        return Err(format!("not found: {}", path.display()));
    }
    let name = validate_name(raw_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| "cannot rename root".to_owned())?;
    let target = parent.join(&name);
    if target == path {
        return Ok(target);
    }
    if entry_exists(&target) {
        return Err(format!("already exists: {name}"));
    }
    transfer::rename_exclusive(path, &target)
        .map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(target)
}

pub(crate) fn duplicate(path: &Path) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| format!("not found: {}", path.display()))?;
    let parent = path
        .parent()
        .ok_or_else(|| "cannot duplicate root".to_owned())?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid file name".to_owned())?;
    let base = match (
        path.file_stem().and_then(|s| s.to_str()),
        path.extension().and_then(|e| e.to_str()),
    ) {
        (Some(stem), Some(ext)) if !meta.is_dir() && !file_name.starts_with('.') => {
            format!("{stem} copy.{ext}")
        },
        _ => format!("{file_name} copy"),
    };
    let target = unique_path(parent, &base);
    transfer::publish_copy(path, &target)
        .map_err(|e| format!("duplicate {}: {e}", path.display()))?;
    Ok(target)
}

pub(crate) fn copy_into(sources: &[PathBuf], dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let sources = transfer::preflight(sources, dest_dir, "copy")?;
    let mut created: Vec<PathBuf> = Vec::new();
    for src in &sources {
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "invalid source name".to_owned())?;
        let target = unique_path(dest_dir, name);
        // Already published targets may have changed hands. Never remove
        // them by name after a later item fails.
        transfer::publish_copy(src, &target).map_err(|e| {
            format!(
                "copied {} items; copy {}: {e}",
                created.len(),
                src.display()
            )
        })?;
        created.push(target);
    }
    Ok(created)
}

pub(crate) fn move_into(
    sources: &[PathBuf],
    dest_dir: &Path,
    moved: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), String> {
    let sources = transfer::preflight(sources, dest_dir, "move")?;
    for src in &sources {
        if src.parent() == Some(dest_dir) {
            continue;
        }
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "invalid source name".to_owned())?;
        let target = unique_path(dest_dir, name);
        if let Err(problem) = transfer::rename_exclusive(src, &target) {
            if problem.kind() != io::ErrorKind::CrossesDevices {
                return Err(format!("move {}: {problem}", src.display()));
            }
            relocate::copy_then_remove(src, &target)?;
        }
        moved.push((src.clone(), target));
    }
    Ok(())
}

/// Prefer the system Trash service on macOS 15+. Never retry a failed
/// service call with a manual move, since some items may already be gone.
pub(crate) fn trash(paths: &[PathBuf], trash_dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if Path::new("/usr/bin/trash").is_file() {
        let sources = transfer::normalize_sources(paths)?;
        for path in &sources {
            let meta =
                fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if path.starts_with(trash_dir) || (meta.is_dir() && is_descendant(trash_dir, path)) {
                return Err(format!("Cannot trash {}", path.display()));
            }
        }
        return macos::system_trash(&sources);
    }
    trash_items(paths, trash_dir).map(drop)
}

/// Move items to the user's OS Trash folder (never permanently unlinking).
/// On Linux, writes the FreeDesktop.org `Trash/info/<name>.trashinfo` record
/// alongside moving the item into `Trash/files/<name>`.
pub(crate) fn trash_items(paths: &[PathBuf], trash_dir: &Path) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(trash_dir)
        .map_err(|e| format!("prepare Trash {}: {e}", trash_dir.display()))?;
    #[cfg(target_os = "linux")]
    let info_dir = trash_dir
        .parent()
        .map(|p| p.join("info"))
        .unwrap_or_else(|| trash_dir.to_path_buf());
    #[cfg(target_os = "linux")]
    fs::create_dir_all(&info_dir)
        .map_err(|e| format!("prepare Trash info {}: {e}", info_dir.display()))?;

    let paths = transfer::normalize_sources(paths)?;
    let mut trashed = Vec::new();
    for src in &paths {
        let src_meta =
            fs::symlink_metadata(src).map_err(|_| format!("not found: {}", src.display()))?;
        if src.parent() == Some(trash_dir) {
            continue;
        }
        if src_meta.is_dir() && is_descendant(trash_dir, src) {
            return Err(format!(
                "cannot trash {} because it contains Trash",
                src.display()
            ));
        }
        let base_name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "invalid source name".to_owned())?;
        #[cfg(target_os = "linux")]
        let dest = unique_trash_path(trash_dir, &info_dir, base_name);
        #[cfg(not(target_os = "linux"))]
        let dest = unique_path(trash_dir, base_name);

        if let Err(problem) = transfer::rename_exclusive(src, &dest) {
            if problem.kind() != io::ErrorKind::CrossesDevices {
                return Err(format!("trash {}: {problem}", src.display()));
            }
            relocate::copy_then_remove(src, &dest)?;
        }
        #[cfg(target_os = "linux")]
        write_trashinfo(&info_dir, src, &dest)?;
        trashed.push(dest);
    }
    Ok(trashed)
}

#[cfg(target_os = "linux")]
fn unique_trash_path(files_dir: &Path, info_dir: &Path, base_name: &str) -> PathBuf {
    let is_free = |name: &str| {
        !entry_exists(&files_dir.join(name))
            && !entry_exists(&info_dir.join(format!("{name}.trashinfo")))
    };
    if is_free(base_name) {
        return files_dir.join(base_name);
    }
    let path = Path::new(base_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(base_name);
    let ext = path.extension().and_then(|e| e.to_str());
    for n in 2..=9999 {
        let next = match ext {
            Some(ext) if !base_name.starts_with('.') => format!("{stem} {n}.{ext}"),
            _ => format!("{base_name} {n}"),
        };
        if is_free(&next) {
            return files_dir.join(next);
        }
    }
    files_dir.join(format!("{base_name}-copy"))
}

#[cfg(target_os = "linux")]
fn write_trashinfo(info_dir: &Path, original: &Path, dest: &Path) -> Result<(), String> {
    use std::io::Write as _;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid trashed file name".to_owned())?;
    let info_path = info_dir.join(format!("{name}.trashinfo"));
    let encoded_path = percent_encode_path(&original.to_string_lossy());
    let timestamp = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    let content = format!("[Trash Info]\nPath={encoded_path}\nDeletionDate={timestamp}\n");
    // Use O_EXCL (`create_new`) so a symlink planted in `Trash/info` is never followed.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&info_path)
        .map_err(|e| format!("write trashinfo {}: {e}", info_path.display()))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("write trashinfo {}: {e}", info_path.display()))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn percent_encode_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            },
            _ => {
                use std::fmt::Write as _;
                let _ = write!(out, "%{byte:02X}");
            },
        }
    }
    out
}

pub(crate) fn default_trash_dir(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join(".Trash")
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
            .join("Trash/files")
    }
}

fn is_descendant(candidate: &Path, ancestor: &Path) -> bool {
    let Ok(cand) = fs::canonicalize(candidate) else {
        return candidate.starts_with(ancestor);
    };
    let Ok(anc) = fs::canonicalize(ancestor) else {
        return candidate.starts_with(ancestor);
    };
    cand.starts_with(&anc)
}

fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        #[cfg(unix)]
        {
            return std::os::unix::fs::symlink(target, dst);
        }
        #[cfg(windows)]
        {
            if fs::metadata(src).is_ok_and(|m| m.is_dir()) {
                return std::os::windows::fs::symlink_dir(target, dst);
            }
            return std::os::windows::fs::symlink_file(target, dst);
        }
    }
    if ft.is_dir() {
        // On Unix create with restrictive 0o700 while populating so private
        // directories are never briefly world-readable, then restore the
        // source directory's permissions after its contents are copied.
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            let mut builder = fs::DirBuilder::new();
            builder.mode(0o700);
            builder.create(dst)?;
        }
        #[cfg(not(unix))]
        fs::create_dir(dst)?;
        // Only clean up after our exclusive create succeeded.
        let result = (|| {
            for entry in fs::read_dir(src)? {
                let entry = entry?;
                copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
            }
            #[cfg(target_os = "macos")]
            return macos::copy_metadata(&File::open(src)?, &File::open(dst)?);
            #[cfg(not(target_os = "macos"))]
            fs::set_permissions(dst, meta.permissions())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(dst);
        }
        result
    } else if ft.is_file() {
        // Use O_EXCL (`create_new`) so a symlink planted at `dst` can never be
        // written through, and preserve the source file's permissions at
        // creation time on Unix so private files (e.g. 0600) are never briefly
        // created with wider permissions.
        #[cfg(unix)]
        let reader = {
            use rustix::fs::{Mode, OFlags, open};
            File::from(open(
                src,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )?)
        };
        #[cfg(not(unix))]
        let reader = File::open(src)?;
        let opened = reader.metadata()?;
        if !opened.is_file() {
            return Err(io::Error::other("source is no longer a regular file"));
        }
        let perms = opened.permissions();
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
            opts.mode(perms.mode());
        }
        let writer = opts.open(dst)?;
        #[cfg(target_os = "macos")]
        let result = macos::copy_file(&reader, &writer);
        #[cfg(not(target_os = "macos"))]
        let result =
            io::copy(&mut &reader, &mut &writer).and_then(|_| writer.set_permissions(perms));
        if result.is_err() {
            let _ = fs::remove_file(dst);
        }
        result
    } else {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cannot copy special file (pipe, socket, or device)",
        ))
    }
}
