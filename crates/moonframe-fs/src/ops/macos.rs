//! Preserve macOS metadata on the same descriptors used for the copy.
use {
    rustix::fs::{CopyfileFlags, copyfile_state_alloc, copyfile_state_free, fcopyfile},
    std::{fs::File, io, path::PathBuf, process::Command},
};

pub(super) fn system_trash(sources: &[PathBuf]) -> Result<(), String> {
    // Paths are absolute. Bound argument bytes even for deep selections.
    for batch in sources.chunks(64) {
        let output = Command::new("/usr/bin/trash")
            .arg("-s")
            .args(batch)
            .output()
            .map_err(|e| format!("Could not start Trash: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "Trash stopped ({}). {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    Ok(())
}

pub(super) fn copy_file(source: &File, target: &File) -> io::Result<()> {
    copy(source, target, CopyfileFlags::ALL)
}

pub(super) fn copy_metadata(source: &File, target: &File) -> io::Result<()> {
    copy(source, target, CopyfileFlags::METADATA)
}

#[allow(unsafe_code)]
fn copy(source: &File, target: &File, flags: CopyfileFlags) -> io::Result<()> {
    let state = copyfile_state_alloc()?;
    // SAFETY: This call owns the freshly allocated state for the entire
    // synchronous copy and frees it exactly once, including on failure.
    let (copied, freed) = unsafe {
        (
            fcopyfile(source, target, state, flags),
            copyfile_state_free(state),
        )
    };
    copied.and(freed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use {
        crate::ops::{duplicate, relocate::copy_then_remove},
        rustix::fs::{XattrFlags, getxattr, setxattr},
        std::{
            fs,
            time::{Duration, SystemTime},
        },
    };

    #[test]
    fn native_trash_refuses_invalid_batch_before_touching_first_item() {
        let root = tempfile::tempdir().unwrap();
        let keep = root.path().join("keep");
        fs::write(&keep, b"keep").unwrap();
        let trash = root.path().join("Trash");
        assert!(crate::ops::trash(&[keep.clone(), root.path().join("missing")], &trash).is_err());
        assert!(keep.exists());
    }

    #[test]
    fn mac_copy_and_move_preserve_file_and_directory_metadata() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("project");
        fs::create_dir(&src).unwrap();
        let file = src.join("readme");
        fs::write(&file, "original").unwrap();
        let attr = "org.moonframe.cabinet.test";
        let stamp = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        for path in [&file, &src] {
            setxattr(path, attr, b"metadata", XattrFlags::empty()).unwrap();
            fs::File::open(path).unwrap().set_modified(stamp).unwrap();
        }
        let duplicate = duplicate(&src).unwrap();
        let moved = root.path().join("moved");
        copy_then_remove(&src, &moved).unwrap();
        assert!(!src.exists());
        for folder in [duplicate, moved] {
            let child = folder.join("readme");
            assert_eq!(fs::read(&child).unwrap(), b"original");
            for path in [child, folder] {
                let mut data = [0u8; 8];
                getxattr(&path, attr, &mut data[..]).unwrap();
                assert_eq!(&data, b"metadata");
                assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), stamp);
            }
        }
    }
}
