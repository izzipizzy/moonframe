//! The folder Cabinet shows, as a [`CollectionSource`]. The coordinator hands
//! over each complete listing it has already read, so a client adds no disk
//! access, no watcher and no row conversion beyond the pages it asks for.
use {
    crate::{
        dir::{Entry, SortBy, epoch_seconds},
        identity::{self, parse},
        listing::{Cache, arrange, keep},
    },
    moonframe_desktop::{
        CollectionAccess, CollectionId, CollectionItem, CollectionLease, CollectionProjection,
        CollectionQuery, CollectionRegistry, CollectionScope, CollectionSnapshot, CollectionSort,
        CollectionSource, Error, HostId, ItemId, Kind, ProviderId,
    },
    std::{
        fs,
        os::unix::fs::MetadataExt as _,
        path::{Path, PathBuf},
        sync::{Arc, Mutex, MutexGuard, PoisonError},
    },
};

struct Folder {
    collection: CollectionId,
    path: PathBuf,
    /// `None` while the folder cannot be read.
    entries: Option<Arc<Vec<Entry>>>,
}

#[derive(Default)]
struct State(Mutex<Option<Folder>>);

impl State {
    fn lock(&self) -> MutexGuard<'_, Option<Folder>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn entries(&self, collection: &CollectionId) -> Result<Arc<Vec<Entry>>, Error> {
        self.lock()
            .as_ref()
            .filter(|folder| folder.collection == *collection)
            .and_then(|folder| folder.entries.clone())
            .ok_or(Error::Unavailable)
    }
}

/// Registers Cabinet's open folder with a host's [`CollectionRegistry`]. Pass
/// it to [`crate::with_collections`]. Only the folder on screen is served, and
/// only to clients the host grants its scope to. Leaving it ends their handles.
#[derive(Clone)]
pub struct FolderCollections(Arc<Shared>);

struct Shared {
    state: Arc<State>,
    lease: CollectionLease,
}

impl Shared {
    fn leave(&self) {
        let folder = self.state.lock().take();
        if let Some(folder) = folder {
            self.lease.withdraw(&folder.collection);
        }
    }
}

impl FolderCollections {
    pub fn register(
        registry: &CollectionRegistry,
        origin: HostId,
        provider: ProviderId,
    ) -> Result<Self, Error> {
        let state = Arc::new(State::default());
        let lease = registry.register(origin, provider, Arc::new(Source(state.clone())))?;
        Ok(Self(Arc::new(Shared { state, lease })))
    }

    /// The scope of the folder on screen, for the trusted host to grant once
    /// the person has agreed. It names the folder without revealing its path.
    pub fn current(&self) -> Option<CollectionScope> {
        let state = self.0.state.lock();
        let collection = state.as_ref()?.collection.clone();
        Some(self.0.lease.scope(collection))
    }
}

/// The coordinator's end. Does nothing until a host installs collections.
#[derive(Default)]
pub(crate) struct Publisher {
    folders: Option<FolderCollections>,
    missed: bool,
}

impl Publisher {
    pub fn install(&mut self, folders: Option<FolderCollections>) {
        self.folders = folders;
    }

    /// Remember lost events until the listing read because of them is ready.
    pub fn missed(&mut self, missed: bool) {
        self.missed |= missed;
    }

    /// Serve a complete listing. Runs on the coordinator, never the UI thread.
    pub fn publish(&mut self, path: &Path, cache: &Cache) {
        let Some(shared) = self.folders.as_ref().map(|folders| &folders.0) else {
            return;
        };
        let Some((entries, error)) = cache.raw(path) else {
            return;
        };
        let missed = std::mem::take(&mut self.missed);
        let entries = error.is_none().then_some(entries);
        let id = folder_id(path);
        // The folder at this path can itself be replaced. An unreadable one
        // keeps its name, so a client sees the failure and the recovery.
        let same = shared.state.lock().as_ref().is_some_and(|folder| {
            folder.path == path && id.as_ref().is_none_or(|id| *id == folder.collection)
        });
        if !same {
            shared.leave();
            *shared.state.lock() = id.map(|collection| Folder {
                collection,
                path: path.to_owned(),
                entries,
            });
            return;
        }
        let mut state = shared.state.lock();
        let Some(folder) = state.as_mut() else {
            return;
        };
        let unchanged = match (&folder.entries, &entries) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        folder.entries = entries;
        let collection = folder.collection.clone();
        drop(state);
        if !unchanged {
            shared.lease.changed(&collection, missed);
        }
    }

    pub fn leave(&mut self) {
        self.missed = false;
        if let Some(folders) = &self.folders {
            folders.0.leave();
        }
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        self.leave();
    }
}

/// Opaque, and the same after a restart or a rename of the folder.
fn folder_id(path: &Path) -> Option<CollectionId> {
    let meta = fs::metadata(path).ok()?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let born = identity::born(&meta, &name);
    CollectionId::new(format!("{:x}-{:x}-{born:016x}", meta.dev(), meta.ino())).ok()
}

struct Source(Arc<State>);

impl CollectionSource for Source {
    fn open(
        &self,
        query: &CollectionQuery,
        _: CollectionAccess,
    ) -> Result<Box<dyn CollectionProjection>, Error> {
        Ok(Box::new(Projection {
            state: self.0.clone(),
            query: query.clone(),
            last: None,
        }))
    }
}

struct Projection {
    state: Arc<State>,
    query: CollectionQuery,
    last: Option<Arc<Listing>>,
}

impl CollectionProjection for Projection {
    fn refresh(&mut self) -> Result<Arc<dyn CollectionSnapshot>, Error> {
        let entries = self.state.entries(&self.query.scope.collection)?;
        let sort = match self.query.sort {
            CollectionSort::Name => SortBy::Name,
            CollectionSort::Modified => SortBy::Modified,
            CollectionSort::Size => SortBy::Size,
            CollectionSort::Kind => SortBy::Kind,
        };
        let order = arrange(&entries, sort, self.query.descending);
        let rows = keep(&entries, &order, self.query.hidden, &self.query.text);
        let next = Listing { entries, rows };
        // Another file changed. This query shows what it did before.
        if let Some(last) = &self.last
            && last.rows.len() == next.rows.len()
            && last.iter().eq(next.iter())
        {
            return Ok(last.clone());
        }
        let next = Arc::new(next);
        self.last = Some(next.clone());
        Ok(next)
    }
}

struct Listing {
    entries: Arc<Vec<Entry>>,
    rows: Vec<usize>,
}

impl Listing {
    fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.rows.iter().map(|&slot| &self.entries[slot])
    }
}

impl CollectionSnapshot for Listing {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn item(&self, index: usize) -> Option<CollectionItem> {
        let entry = &self.entries[*self.rows.get(index)?];
        Some(CollectionItem {
            // A file that vanished during the scan has no creation time. It
            // can be listed, but `find` will not vouch for it.
            id: ItemId::new(
                entry
                    .item()
                    .unwrap_or_else(|| format!("{:016x}-0", entry.id)),
            )
            .ok()?,
            kind: Kind::new(if entry.symlink {
                "link"
            } else if entry.dir {
                "folder"
            } else {
                "file"
            })
            .ok()?,
            label: entry.name.clone(),
            size: entry.size,
            modified: entry.modified.map(epoch_seconds),
        })
    }

    fn find(&self, id: &ItemId) -> Option<usize> {
        let (id, born) = parse(id.as_str()).filter(|(_, born)| *born != 0)?;
        identity::only(
            self.iter()
                .enumerate()
                .filter(|(_, entry)| entry.id == id && entry.born == born)
                .map(|(index, _)| index),
        )
    }
}

// keep-sorted start
#[cfg(test)]
mod bench;
#[cfg(test)]
mod tests;
// keep-sorted end
