//! Safe filesystem write operations for `moonframe-fs`: mkdir, rename,
//! duplicate, copy, move, and move-to-Trash.

use std::{
    fs, io,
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

/// Pick a non-colliding path in `dir` starting from `base_name`.
pub(crate) fn unique_path(dir: &Path, base_name: &str) -> PathBuf {
    let candidate = dir.join(base_name);
    if !candidate.exists() {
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
        if !p.exists() {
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
    if !path.exists() {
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
    if target.exists() {
        return Err(format!("already exists: {name}"));
    }
    fs::rename(path, &target).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(target)
}

pub(crate) fn duplicate(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("not found: {}", path.display()));
    }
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
        (Some(stem), Some(ext)) if !path.is_dir() && !file_name.starts_with('.') => {
            format!("{stem} copy.{ext}")
        },
        _ => format!("{file_name} copy"),
    };
    let target = unique_path(parent, &base);
    copy_recursive(path, &target).map_err(|e| format!("duplicate {}: {e}", path.display()))?;
    Ok(target)
}

pub(crate) fn copy_into(sources: &[PathBuf], dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err(format!(
            "destination is not a folder: {}",
            dest_dir.display()
        ));
    }
    let mut created = Vec::new();
    for src in sources {
        if !src.exists() {
            return Err(format!("not found: {}", src.display()));
        }
        if src.is_dir() && is_descendant(dest_dir, src) {
            return Err(format!("cannot copy {} into itself", src.display()));
        }
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "invalid source name".to_owned())?;
        let target = unique_path(dest_dir, name);
        copy_recursive(src, &target).map_err(|e| format!("copy {}: {e}", src.display()))?;
        created.push(target);
    }
    Ok(created)
}

pub(crate) fn move_into(sources: &[PathBuf], dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err(format!(
            "destination is not a folder: {}",
            dest_dir.display()
        ));
    }
    let mut moved = Vec::new();
    for src in sources {
        if !src.exists() {
            return Err(format!("not found: {}", src.display()));
        }
        if src.parent() == Some(dest_dir) {
            continue;
        }
        if src.is_dir() && is_descendant(dest_dir, src) {
            return Err(format!("cannot move {} into itself", src.display()));
        }
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "invalid source name".to_owned())?;
        let target = unique_path(dest_dir, name);
        if fs::rename(src, &target).is_err() {
            // Cross-device move fallback: copy then remove source.
            copy_recursive(src, &target).map_err(|e| format!("move {}: {e}", src.display()))?;
            if src.is_dir() {
                fs::remove_dir_all(src).map_err(|e| format!("cleanup {}: {e}", src.display()))?;
            } else {
                fs::remove_file(src).map_err(|e| format!("cleanup {}: {e}", src.display()))?;
            }
        }
        moved.push(target);
    }
    Ok(moved)
}

/// Move items to the user's OS Trash folder (never permanently unlinking).
pub(crate) fn trash_items(paths: &[PathBuf], trash_dir: &Path) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(trash_dir)
        .map_err(|e| format!("prepare Trash {}: {e}", trash_dir.display()))?;
    move_into(paths, trash_dir)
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
    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(src, dst)?;
        Ok(())
    }
}
