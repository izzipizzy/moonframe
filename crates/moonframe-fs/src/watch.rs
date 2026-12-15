//! Non-recursive OS notifications. Coalesce bursts before waking the coordinator.
use {
    crate::workers::Event,
    notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _},
    std::{
        collections::BTreeSet,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::Sender,
        },
    },
};

pub(super) struct DirWatcher {
    watcher: RecommendedWatcher,
    pending: Arc<AtomicBool>,
    watched: BTreeSet<PathBuf>,
}

impl DirWatcher {
    pub fn new(events: Sender<Event>) -> notify::Result<Self> {
        let pending = Arc::new(AtomicBool::new(false));
        let flag = pending.clone();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|e| {
                matches!(
                    e.kind,
                    EventKind::Create(_)
                        | EventKind::Modify(_)
                        | EventKind::Remove(_)
                        | EventKind::Any
                )
            }) && !flag.swap(true, Ordering::Relaxed)
            {
                let _ = events.send(Event::Changed);
            }
        })?;
        Ok(Self {
            watcher,
            pending,
            watched: BTreeSet::new(),
        })
    }

    pub fn acknowledge(&self) {
        self.pending.store(false, Ordering::Relaxed);
    }

    pub fn set_paths(&mut self, paths: &[PathBuf]) {
        self.watched.retain(|old| {
            if paths.contains(old) {
                return true;
            }
            let _ = self.watcher.unwatch(old);
            false
        });
        for path in paths {
            if !self.watched.contains(path)
                && self
                    .watcher
                    .watch(path, RecursiveMode::NonRecursive)
                    .is_ok()
            {
                self.watched.insert(path.clone());
            }
        }
    }
}
