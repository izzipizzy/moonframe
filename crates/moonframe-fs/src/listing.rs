//! Immutable directory snapshots. The provider sorts indices, never the shared
//! entries: old frames can finish using their own order without taking a lock.
use {
    crate::dir::{Entry, SortBy, compare},
    moonframe_core::{Data, ListSource, SharedList},
    std::{
        collections::VecDeque,
        path::{Path, PathBuf},
        sync::Arc,
    },
};

#[derive(Debug)]
struct Rows {
    entries: Arc<Vec<Entry>>,
    indices: Arc<Vec<usize>>,
    revision: u64,
}

impl ListSource for Rows {
    fn len(&self) -> usize {
        self.indices.len()
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn get(&self, index: usize) -> Option<Data> {
        Some(self.entries[*self.indices.get(index)?].row())
    }
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct Options {
    pub sort: SortBy,
    pub descending: bool,
    pub show_hidden: bool,
    pub query: String,
}

struct Directory {
    path: PathBuf,
    entries: Arc<Vec<Entry>>,
    error: Option<String>,
    partial: bool,
    order: Arc<Vec<usize>>,
    view: Option<(Options, Data)>,
}

#[derive(Default)]
pub(super) struct Cache {
    recent: VecDeque<Directory>,
    revision: u64,
}

impl Cache {
    // Only complete snapshots can supply metadata to external consumers.
    pub fn raw(&self, path: &Path) -> Option<(Arc<Vec<Entry>>, Option<String>)> {
        let dir = self.recent.iter().find(|d| d.path == path && !d.partial)?;
        Some((dir.entries.clone(), dir.error.clone()))
    }

    pub fn store(&mut self, path: PathBuf, result: Result<Vec<Entry>, String>) -> bool {
        let (entries, error) = match result {
            Ok(rows) => (rows, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        if let Some(pos) = self.recent.iter().position(|d| d.path == path) {
            let old = &self.recent[pos];
            if !old.partial && old.entries.as_ref() == &entries && old.error == error {
                return false;
            }
            self.recent.remove(pos);
        }
        self.recent.push_front(Directory {
            path,
            entries: Arc::new(entries),
            error,
            partial: false,
            order: Arc::default(),
            view: None,
        });
        true
    }

    /// Provisional rows of a scan in progress. A complete listing already on
    /// screen is kept until the final one replaces it.
    pub fn store_partial(&mut self, path: PathBuf, entries: Vec<Entry>) -> bool {
        if self.recent.iter().any(|d| d.path == path && !d.partial) {
            return false;
        }
        self.recent.retain(|d| d.path != path);
        self.recent.push_front(Directory {
            path,
            entries: Arc::new(entries),
            error: None,
            partial: true,
            order: Arc::default(),
            view: None,
        });
        true
    }

    // Never evict an on-screen Miller column. Bound both the number and the
    // cumulative size of inactive listings, including empty directories.
    pub fn retain(&mut self, visible: &[PathBuf]) {
        let mut left = 100_000usize;
        let mut slots = 12usize;
        self.recent.retain(|d| {
            if visible.contains(&d.path) {
                return true;
            }
            if d.error.is_some() || slots == 0 || d.entries.len() > left {
                return false;
            }
            slots -= 1;
            left -= d.entries.len();
            true
        });
    }

    pub fn view(&mut self, path: &Path, options: &Options) -> Option<Data> {
        let pos = self.recent.iter().position(|d| d.path == path)?;
        if pos != 0 {
            let dir = self.recent.remove(pos)?;
            self.recent.push_front(dir);
        }
        let d = self.recent.front_mut()?;
        if let Some((previous, data)) = &d.view
            && previous == options
        {
            return Some(data.clone());
        }
        if d.view
            .as_ref()
            .is_none_or(|(o, _)| o.sort != options.sort || o.descending != options.descending)
        {
            let mut indices: Vec<_> = (0..d.entries.len()).collect();
            indices.sort_unstable_by(|&a, &b| compare(&d.entries[a], &d.entries[b], options.sort));
            if options.descending {
                indices.reverse();
            }
            d.order = Arc::new(indices);
        }
        let indices = if options.show_hidden && options.query.is_empty() {
            d.order.clone()
        } else {
            let needle = options.query.to_lowercase();
            Arc::new(
                d.order
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let e = &d.entries[i];
                        (options.show_hidden || !e.hidden) && e.folded.contains(&needle)
                    })
                    .collect(),
            )
        };
        self.revision += 1;
        let rows = SharedList::new(Arc::new(Rows {
            entries: d.entries.clone(),
            indices,
            revision: self.revision,
        }));
        let data = Data::map([
            ("path", path.to_string_lossy().into_owned().into()),
            ("error", d.error.clone().map_or(Data::Nil, Data::String)),
            ("partial", d.partial.into()),
            ("total", (rows.len() as i64).into()),
            ("revision", (self.revision as i64).into()),
            ("entries", Data::VirtualList(rows)),
        ]);
        d.view = Some((options.clone(), data.clone()));
        Some(data)
    }
}
