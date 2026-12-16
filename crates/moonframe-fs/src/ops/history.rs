//! Session-only undo for relocations. Never delete or overwrite to undo.
use {
    crate::ops::{entry_exists, transfer::rename_exclusive},
    std::{
        collections::VecDeque,
        fs,
        path::{Path, PathBuf},
        time::SystemTime,
    },
};

#[derive(PartialEq)]
struct Identity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    created: Option<SystemTime>,
    modified: SystemTime,
    len: u64,
}

impl Identity {
    fn read(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        let meta = fs::symlink_metadata(path).ok()?;
        let created = meta.created().ok();
        #[cfg(not(unix))]
        created?;
        Some(Self {
            #[cfg(unix)]
            dev: meta.dev(),
            #[cfg(unix)]
            ino: meta.ino(),
            created,
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }
}

#[derive(PartialEq)]
struct Folder {
    path: PathBuf,
    #[cfg(unix)]
    id: (u64, u64),
}

impl Folder {
    fn of(item: &Path) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        let path = item.parent()?.canonicalize().ok()?;
        #[cfg(unix)]
        let meta = fs::metadata(&path).ok()?;
        Some(Self {
            path,
            #[cfg(unix)]
            id: (meta.dev(), meta.ino()),
        })
    }
}

struct Change {
    current: PathBuf,
    previous: PathBuf,
    identity: Identity,
    current_folder: Folder,
    previous_folder: Folder,
}

impl Change {
    fn validate(&self) -> Result<(), String> {
        if Identity::read(&self.current).as_ref() != Some(&self.identity) {
            return Err(format!(
                "Item changed or missing: {}",
                self.current.display()
            ));
        }
        if entry_exists(&self.previous) {
            return Err(format!("Already exists: {}", self.previous.display()));
        }
        if Folder::of(&self.previous).as_ref() != Some(&self.previous_folder)
            || Folder::of(&self.current).as_ref() != Some(&self.current_folder)
        {
            return Err(format!(
                "Folder changed: {}",
                self.previous_folder.path.display()
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct History {
    undo: VecDeque<Vec<Change>>,
    redo: VecDeque<Vec<Change>>,
}

impl History {
    /// A new write is a history boundary unless we can reverse it safely.
    pub(crate) fn record(&mut self, paths: &[(PathBuf, PathBuf)]) {
        self.redo.clear();
        let changes: Option<Vec<_>> = paths
            .iter()
            .map(|(old, new)| {
                let current_folder = Folder::of(new)?;
                let previous_folder = Folder::of(old)?;
                #[cfg(unix)]
                if current_folder.id.0 != previous_folder.id.0 {
                    return None;
                }
                Some(Change {
                    identity: Identity::read(new)?,
                    current_folder,
                    previous_folder,
                    current: new.clone(),
                    previous: old.clone(),
                })
            })
            .collect();
        let Some(batch) = changes.filter(|v| !v.is_empty()) else {
            self.undo.clear();
            return;
        };
        self.undo.push_back(batch);
        if self.undo.len() > 32 {
            self.undo.pop_front();
        }
    }

    pub(crate) fn replay(&mut self, redo: bool) -> Result<(), String> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let batch = from.back_mut().ok_or(if redo {
            "Nothing to redo"
        } else {
            "Nothing to undo"
        })?;
        for change in batch.iter() {
            change.validate()?;
        }
        let mut done = Vec::new();
        while let Some(change) = batch.last() {
            let result = change.validate().and_then(|()| {
                rename_exclusive(&change.current, &change.previous)
                    .map_err(|e| format!("{}: {e}", change.current.display()))
            });
            if let Err(error) = result {
                let count = done.len();
                if count > 0 {
                    to.push_back(done);
                }
                return Err(format!("{count} items restored before failure: {error}"));
            }
            if let Some(mut change) = batch.pop() {
                std::mem::swap(&mut change.current, &mut change.previous);
                std::mem::swap(&mut change.current_folder, &mut change.previous_folder);
                done.push(change);
            }
        }
        from.pop_back();
        to.push_back(done);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use {
        crate::ops::{history::History, move_into},
        std::fs,
    };

    #[cfg(unix)]
    #[test]
    fn undo_refuses_recreated_parent() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("old");
        fs::create_dir(&parent).unwrap();
        let old = parent.join("file");
        let new = root.path().join("file");
        fs::write(&old, b"original").unwrap();
        fs::rename(&old, &new).unwrap();
        let mut history = History::default();
        history.record(&[(old.clone(), new.clone())]);
        fs::rename(&parent, root.path().join("renamed")).unwrap();
        fs::create_dir(&parent).unwrap();
        assert!(history.replay(false).is_err());
        assert!(new.is_file());
        assert!(!old.exists());
    }

    #[test]
    fn undo_redo_use_actual_collision_names_and_protect_replacements() {
        let root = tempfile::tempdir().unwrap();
        let dst = root.path().join("dst");
        fs::create_dir(&dst).unwrap();
        let a = root.path().join("a");
        let b = root.path().join("b");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        fs::write(dst.join("a"), b"occupied").unwrap();
        let mut changes = Vec::new();
        move_into(&[a.clone(), b.clone()], &dst, &mut changes).unwrap();
        let mut history = History::default();
        history.record(&changes);
        fs::write(&a, b"block").unwrap();
        assert!(history.replay(false).is_err());
        assert!(!b.exists());
        assert_eq!(fs::read(&a).unwrap(), b"block");
        fs::remove_file(&a).unwrap();
        history.replay(false).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"a");
        assert_eq!(fs::read(&b).unwrap(), b"b");
        history.replay(true).unwrap();
        assert_eq!(fs::read(dst.join("a 2")).unwrap(), b"a");
        assert_eq!(fs::read(dst.join("a")).unwrap(), b"occupied");
        fs::write(dst.join("b"), b"edited").unwrap();
        assert!(history.replay(false).is_err());
        assert!(!a.exists());
    }
}
