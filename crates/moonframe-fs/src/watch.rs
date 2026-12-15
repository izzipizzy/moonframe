//! Non-recursive FSEvents / OS directory watcher for `moonframe-fs`.

use {
    notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _},
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::mpsc::{self, Receiver},
    },
};

pub(crate) struct DirWatcher {
    watcher: RecommendedWatcher,
    events: Receiver<notify::Result<Event>>,
    watched: BTreeSet<PathBuf>,
}

impl DirWatcher {
    pub(crate) fn new() -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })?;
        Ok(Self {
            watcher,
            events: rx,
            watched: BTreeSet::new(),
        })
    }

    /// Synchronize the set of watched directories with `paths`.
    pub(crate) fn set_paths(&mut self, paths: &[PathBuf]) {
        let desired: BTreeSet<PathBuf> = paths.iter().cloned().collect();
        let to_remove: Vec<PathBuf> = self.watched.difference(&desired).cloned().collect();
        for old in to_remove {
            let _ = self.watcher.unwatch(&old);
            self.watched.remove(&old);
        }
        for path in desired {
            if !self.watched.contains(&path) && self.watch_one(&path) {
                self.watched.insert(path);
            }
        }
    }

    fn watch_one(&mut self, path: &Path) -> bool {
        self.watcher
            .watch(path, RecursiveMode::NonRecursive)
            .is_ok()
    }

    /// Drain pending OS events and report whether any filesystem mutation occurred.
    pub(crate) fn drain_changed(&self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            if let Ok(ev) = event {
                match ev.kind {
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => {
                        changed = true;
                    },
                    _ => {},
                }
            }
        }
        changed
    }
}
