//! Transfer safety helpers: up-front validation of whole batches, source
//! de-duplication, and rollback of partial results so a failed copy or move
//! never leaves half-written targets behind.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{copy_recursive, is_descendant};

/// Remove a path that existed before the operation, reporting failure.
pub(super) fn remove_source(path: &Path, is_dir: bool) -> io::Result<()> {
    if is_dir {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Never discard a completed copy after a partial recursive source removal.
pub(super) fn copy_then_remove(src: &Path, target: &Path, is_dir: bool) -> Result<(), String> {
    copy_recursive(src, target).map_err(|e| format!("move {}: {e}", src.display()))?;
    if let Err(e) = remove_source(src, is_dir) {
        return Err(format!(
            "copy kept at {}; cleanup {}: {e}",
            target.display(),
            src.display()
        ));
    }
    Ok(())
}

/// Drop duplicates and any source nested inside another selected folder, and
/// reject relative or empty paths.
pub(super) fn normalize_sources(sources: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut unique: Vec<PathBuf> = Vec::new();
    for src in sources {
        if src.as_os_str().is_empty() || !src.is_absolute() {
            return Err(format!("invalid source path: {}", src.display()));
        }
        if src.parent().is_none() {
            return Err("cannot transfer the filesystem root".to_owned());
        }
        if !unique.contains(src) {
            unique.push(src.clone());
        }
    }
    let kept = unique
        .iter()
        .filter(|candidate| {
            !unique
                .iter()
                .any(|other| other != *candidate && candidate.starts_with(other))
        })
        .cloned()
        .collect();
    Ok(kept)
}

/// Validate a whole batch before touching the disk. `moving` additionally
/// treats an item already in `dest_dir` as a harmless no-op.
pub(super) fn preflight(
    sources: &[PathBuf],
    dest_dir: &Path,
    verb: &str,
) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err(format!(
            "destination is not a folder: {}",
            dest_dir.display()
        ));
    }
    let sources = normalize_sources(sources)?;
    for src in &sources {
        let meta =
            fs::symlink_metadata(src).map_err(|_| format!("not found: {}", src.display()))?;
        if src.file_name().and_then(|n| n.to_str()).is_none() {
            return Err("invalid source name".to_owned());
        }
        if meta.is_dir() && is_descendant(dest_dir, src) {
            return Err(format!("cannot {verb} {} into itself", src.display()));
        }
    }
    Ok(sources)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn copy_failure_never_deletes_a_preexisting_target() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let target = root.path().join("target");
        fs::write(&source, "source").unwrap();
        fs::write(&target, "existing").unwrap();
        assert!(copy_then_remove(&source, &target, false).is_err());
        assert_eq!(fs::read_to_string(target).unwrap(), "existing");
        assert!(source.exists());
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mf-transfer-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalize_dedupes_and_drops_nested() {
        let base = std::env::temp_dir();
        let a = base.join("x").join("a");
        let nested = a.join("b");
        let out = normalize_sources(&[a.clone(), nested, a.clone()]).unwrap();
        assert_eq!(out, vec![a]);
        assert!(normalize_sources(&[PathBuf::from("rel")]).is_err());
        let root = base.ancestors().last().unwrap().to_path_buf();
        assert!(normalize_sources(&[root]).is_err());
    }

    #[test]
    fn batch_is_all_or_nothing_on_bad_source() {
        let root = temp("batch");
        let dest = root.join("dest");
        fs::create_dir(&dest).unwrap();
        let good = root.join("good.txt");
        fs::write(&good, "x").unwrap();
        let missing = root.join("missing.txt");
        assert!(super::super::copy_into(&[good.clone(), missing], &dest).is_err());
        assert!(!dest.join("good.txt").exists());
        assert!(super::super::move_into(&[good.clone(), root.join("nope")], &dest).is_err());
        assert!(good.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_batch_duplicates_collapse() {
        let root = temp("dups");
        let dest = root.join("dest");
        fs::create_dir(&dest).unwrap();
        let f = root.join("f.txt");
        fs::write(&f, "x").unwrap();
        let moved = super::super::move_into(&[f.clone(), f.clone()], &dest).unwrap();
        assert_eq!(moved.len(), 1);
        assert!(!f.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_copy_leaves_no_partial_target() {
        let root = temp("partial");
        let src = root.join("tree");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("ok.txt"), "x").unwrap();
        #[cfg(unix)]
        {
            // A socket cannot be copied, so the copy fails midway.
            let _sock = std::os::unix::net::UnixListener::bind(src.join("sock")).unwrap();
            let target = root.join("out");
            assert!(copy_recursive(&src, &target).is_err());
            assert!(!target.exists());
        }
        let _ = fs::remove_dir_all(&root);
    }
}
