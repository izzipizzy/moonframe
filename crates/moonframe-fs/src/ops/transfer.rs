//! Validate a batch before the first write and protect occupied destinations.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::ops::is_descendant;

/// Choosing a free name does not reserve it. Enforce exclusivity at commit.
pub(super) fn rename_exclusive(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, src, CWD, dst, RenameFlags::NOREPLACE)?;
        Ok(())
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
    {
        if crate::ops::entry_exists(dst) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(src, dst)
    }
}

/// Keep partial files out of the destination namespace. A racing creator
/// wins the requested name, and we clean up only our private staging tree.
pub(super) fn publish_copy(
    src: &Path,
    dst: &Path,
    meter: &mut crate::operations::Meter,
) -> io::Result<()> {
    stage_copy(src, dst, meter, |item| rename_exclusive(item, dst))
}

pub(super) fn stage_copy(
    src: &Path,
    dst: &Path,
    meter: &mut crate::operations::Meter,
    publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = dst.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| io::Error::other(e.to_string()))?;
    let stage = parent.join(format!(".cabinet-{:032x}", u128::from_le_bytes(random)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        fs::DirBuilder::new().mode(0o700).create(&stage)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(&stage)?;
    let item = stage.join("item");
    let result = crate::ops::copy_tree(src, &item, meter)
        .and_then(|()| meter.advance(0))
        .and_then(|()| publish(&item));
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    } else {
        let _ = fs::remove_dir(stage);
    }
    result
}

/// Drop duplicates and any source nested inside another selected folder, and
/// reject relative or empty paths.
pub(super) fn normalize_sources(sources: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut unique = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for src in sources {
        if src.as_os_str().is_empty() || !src.is_absolute() {
            return Err(format!("invalid source path: {}", src.display()));
        }
        if src.parent().is_none() {
            return Err("cannot transfer the filesystem root".to_owned());
        }
        if seen.insert(src.as_path()) {
            unique.push(src.clone());
        }
    }
    unique.retain(|path| !path.ancestors().skip(1).any(|parent| seen.contains(parent)));
    Ok(unique)
}

/// Validate a whole batch before the first write.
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
    use {
        crate::ops::{
            copy_into, move_into,
            relocate::copy_then_remove,
            transfer::{normalize_sources, rename_exclusive},
        },
        std::{fs, path::PathBuf},
    };

    #[test]
    fn occupied_destination_is_never_replaced_at_commit() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("incoming");
        let dst = dir.path().join("occupied");
        fs::write(&src, "source").unwrap();
        fs::write(&dst, "existing").unwrap();
        assert!(rename_exclusive(&src, &dst).is_err());
        assert_eq!(fs::read(&src).unwrap(), b"source");
        assert_eq!(fs::read(&dst).unwrap(), b"existing");
    }

    #[test]
    fn copy_failure_never_deletes_a_preexisting_target() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let target = root.path().join("target");
        fs::write(&source, "source").unwrap();
        fs::write(&target, "existing").unwrap();
        assert!(copy_then_remove(&source, &target).is_err());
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
        assert!(copy_into(&[good.clone(), missing], &dest).is_err());
        assert!(!dest.join("good.txt").exists());
        assert!(move_into(&[good.clone(), root.join("nope")], &dest, &mut Vec::new()).is_err());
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
        let mut moved = Vec::new();
        move_into(&[f.clone(), f.clone()], &dest, &mut moved).unwrap();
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
            assert!(crate::ops::copy_recursive(&src, &target).is_err());
            assert!(!target.exists());
        }
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn cancel_discards_private_copy_stage() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("source");
        fs::write(&file, vec![1u8; 524288]).unwrap();
        let dst = root.path().join("copy");
        let mut meter = crate::operations::Meter::default();
        meter.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(crate::ops::transfer::publish_copy(&file, &dst, &mut meter).is_err());
        assert!(file.exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
