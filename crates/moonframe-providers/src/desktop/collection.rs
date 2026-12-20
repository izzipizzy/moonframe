//! Show a granted collection in an app's own virtual list.
//!
//! [`CollectionProvider`] is a native provider for one approved UI mod. It
//! publishes the total and a lazy `entries` list at once, and loads only the
//! pages the visible range needs. The selection is an object, not a row: each
//! snapshot holds its row for that same revision, or none.
use {
    crate::native::{Handle, Native},
    moonframe_core::{Data, ListSource, SharedList},
    moonframe_desktop::{
        CollectionAnchor, CollectionClient, CollectionHandle, CollectionItem, CollectionQuery,
        CollectionState, CollectionWatchCanceller, Error, MAX_COLLECTION_PAGE,
    },
    std::{
        collections::BTreeMap,
        sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
        thread,
    },
};

/// Enough for a tall window and the rows around it.
const MAX_LOADED_PAGES: u64 = 4;
const PAGE: u64 = MAX_COLLECTION_PAGE as u64;

/// Messages from the owner mod, rows counted from 1 as in Luau:
///
/// - `{ show = { first, last, revision } }` loads the pages around these rows;
/// - `{ select = row, revision }` or `{ select = false }` moves the selection;
/// - `{ reopen = true }` tries again after `state = "unavailable"`.
///
/// Publishes `{ state, code?, revision, total, entries, selected?, item?, lost }`.
/// A row that is not loaded yet is nil. `lost` says the selected object is
/// gone or was replaced. An outdated `revision` is ignored.
pub struct CollectionProvider {
    owner: String,
    model: Arc<Mutex<Model>>,
}

impl CollectionProvider {
    /// The client must already hold a grant for the query's scope.
    pub fn new(client: CollectionClient, query: CollectionQuery, owner: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            model: Arc::new(Mutex::new(Model {
                client,
                query,
                open: None,
                pages: BTreeMap::new(),
                shown: (0, 0),
                anchor: None,
                selected: None,
                lost: false,
                code: None,
                sequence: 0,
                last: None,
            })),
        }
    }
}

struct Opened {
    state: CollectionState,
    stop: CollectionWatchCanceller,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

struct Model {
    client: CollectionClient,
    query: CollectionQuery,
    open: Option<Opened>,
    pages: BTreeMap<u64, Arc<Vec<CollectionItem>>>,
    /// First and last wanted page.
    shown: (u64, u64),
    anchor: Option<CollectionAnchor>,
    selected: Option<u64>,
    lost: bool,
    code: Option<Error>,
    /// Identifies published rows, also between loads at one revision.
    sequence: u64,
    last: Option<Data>,
}

fn lock(model: &Mutex<Model>) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Model {
    fn fail(&mut self, code: Error) {
        if self.code == Some(code) && self.pages.is_empty() {
            return; // The same empty list again.
        }
        self.pages.clear();
        self.selected = None;
        self.code = Some(code);
        self.sequence += 1;
    }

    /// Read the wanted pages and find the selection, all at one revision. If
    /// the contents move meanwhile, the watch reports it and this runs again.
    fn load(&mut self, state: CollectionState) -> Result<(), Error> {
        if let Some(open) = &mut self.open
            && open.state.revision != state.revision
        {
            self.pages.clear();
            open.state = state.clone();
        }
        let last = state.total.saturating_sub(1) / PAGE;
        let first = self.shown.0.min(last);
        let wanted = first..=self.shown.1.clamp(first, last);
        self.pages.retain(|page, _| wanted.contains(page));
        let at = (&state.handle, state.revision);
        for page in wanted {
            if !self.pages.contains_key(&page) {
                let loaded = self
                    .client
                    .page(at.0, at.1, page * PAGE, MAX_COLLECTION_PAGE)?;
                self.pages.insert(page, Arc::new(loaded.items));
            }
        }
        if let Some(anchor) = &mut self.anchor {
            self.selected = self.client.seek(at.0, at.1, anchor)?;
            match self.selected {
                Some(offset) => anchor.offset = offset,
                // Never the row that now stands at the old offset.
                None => {
                    self.anchor = None;
                    self.lost = true;
                },
            }
        }
        self.code = None;
        self.sequence += 1;
        Ok(())
    }

    fn refresh(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let result = self
            .client
            .current(&open.state.handle)
            .and_then(|state| self.load(state));
        match result {
            // Already outdated. The watch has the next revision waiting.
            Ok(()) | Err(Error::Stale) => {},
            Err(code) => self.fail(code),
        }
    }

    fn receive(&mut self, message: &Data) {
        let number = |data: Option<&Data>| {
            data.and_then(Data::as_i64)
                .and_then(|row| u64::try_from(row).ok()?.checked_sub(1))
        };
        let Some(open) = &self.open else {
            return;
        };
        let current = |data: &Data| {
            data.get("revision").and_then(Data::as_str) == Some(&open.state.revision.to_string())
        };
        if let Some(show) = message.get("show").filter(|show| current(show)) {
            let Some((first, last)) = number(show.get("first")).zip(number(show.get("last")))
            else {
                return;
            };
            // One row past each edge, so the next page loads before it shows.
            let first = first.saturating_sub(1) / PAGE;
            let last = (last.saturating_add(1) / PAGE)
                .clamp(first, first.saturating_add(MAX_LOADED_PAGES - 1));
            if self.shown != (first, last) {
                self.shown = (first, last);
                self.refresh();
            }
        } else if message.get("select").and_then(Data::as_bool) == Some(false) {
            (self.anchor, self.selected, self.lost) = (None, None, false);
        } else if let Some(row) = number(message.get("select")).filter(|_| current(message)) {
            let item = self
                .pages
                .get(&(row / PAGE))
                .and_then(|page| page.get((row % PAGE) as usize));
            if let Some(item) = item {
                self.anchor = Some(CollectionAnchor::new(
                    self.query.scope.clone(),
                    item.id.clone(),
                    row,
                ));
                (self.selected, self.lost) = (Some(row), false);
            }
        }
    }

    fn publish(&mut self, host: &Handle) {
        let total = self.open.as_ref().map_or(0, |open| open.state.total);
        let ready = self.open.is_some() && self.code.is_none();
        let unchanged = self.last.as_ref().and_then(|last| {
            let Some(Data::VirtualList(rows)) = last.get("entries") else {
                return None;
            };
            (rows.revision() == self.sequence).then(|| rows.clone())
        });
        let entries = unchanged.unwrap_or_else(|| {
            SharedList::new(Arc::new(Rows {
                sequence: self.sequence,
                total: if ready {
                    total as usize
                } else {
                    0
                },
                pages: self.pages.clone(),
            }))
        });
        let optional = |value: Option<Data>| value.unwrap_or(Data::Nil);
        let data = Data::map([
            (
                "state",
                if ready {
                    "ready"
                } else {
                    "unavailable"
                }
                .into(),
            ),
            ("code", optional(self.code.map(|code| code.code().into()))),
            (
                "revision",
                self.open
                    .as_ref()
                    .map_or(0, |open| open.state.revision)
                    .to_string()
                    .into(),
            ),
            ("total", (entries.len() as i64).into()),
            ("entries", Data::VirtualList(entries)),
            (
                "selected",
                optional(self.selected.map(|row| (row as i64 + 1).into())),
            ),
            (
                "item",
                optional(
                    self.anchor
                        .as_ref()
                        .map(|anchor| anchor.item.to_string().into()),
                ),
            ),
            ("lost", self.lost.into()),
        ]);
        if self.last.as_ref() != Some(&data) {
            self.last = Some(data.clone());
            host.publish(data);
        }
    }
}

/// Open the query and watch it from a thread of its own, which sleeps until
/// the owner reports a change.
fn open(shared: &Arc<Mutex<Model>>, host: &Handle) {
    let mut model = lock(shared);
    if let Some(old) = model.open.take() {
        let _ = model.client.close(&old.state.handle);
    }
    let opened = model.client.open(model.query.clone()).and_then(|state| {
        let watch = model.client.watch(&state.handle, state.revision)?;
        Ok((state, watch))
    });
    match opened {
        Err(code) => model.fail(code),
        Ok((state, mut watch)) => {
            let handle = state.handle.clone();
            model.open = Some(Opened {
                state: state.clone(),
                stop: watch.canceller(),
            });
            model.pages.clear();
            match model.load(state) {
                Ok(()) | Err(Error::Stale) => {},
                Err(code) => model.fail(code),
            }
            let (shared, host) = (Arc::downgrade(shared), host.clone());
            let spawned = thread::Builder::new()
                .name("collection-watch".into())
                .spawn(move || {
                    loop {
                        let event = watch.recv().map(|_| ());
                        if !changed(&shared, &handle, event, &host) {
                            break;
                        }
                    }
                });
            if spawned.is_err() {
                model.open = None;
                model.fail(Error::Unavailable);
            }
        },
    }
    model.publish(host);
}

/// Returns whether to keep watching.
fn changed(
    shared: &Weak<Mutex<Model>>,
    handle: &CollectionHandle,
    event: Result<(), Error>,
    host: &Handle,
) -> bool {
    let Some(shared) = shared.upgrade() else {
        return false;
    };
    let mut model = lock(&shared);
    // Reopened meanwhile: that watch has its own thread.
    if model
        .open
        .as_ref()
        .is_none_or(|open| open.state.handle != *handle)
    {
        return false;
    }
    let mut watching = true;
    if let Err(code) = event {
        // An unreadable folder may recover. A closed handle does not.
        watching = model.client.current(handle) != Err(Error::Stale);
        if !watching {
            model.open = None;
        }
        model.fail(code);
    } else {
        model.refresh();
    }
    model.publish(host);
    watching
}

impl Native for CollectionProvider {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        open(&self.model, host);
        Ok(())
    }

    fn needs_tick(&self) -> bool {
        false
    }

    fn tick(&mut self, _: &Handle) {}

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        if from != self.owner {
            return;
        }
        if message.get("reopen").and_then(Data::as_bool) == Some(true) {
            open(&self.model, host);
            return;
        }
        let mut model = lock(&self.model);
        model.receive(&message);
        model.publish(host);
    }
}

impl Drop for CollectionProvider {
    fn drop(&mut self) {
        let mut model = lock(&self.model);
        if let Some(old) = model.open.take() {
            let _ = model.client.close(&old.state.handle);
        }
    }
}

/// Only loaded pages. Reading a row never reaches the owner or takes a lock.
#[derive(Debug)]
struct Rows {
    sequence: u64,
    total: usize,
    pages: BTreeMap<u64, Arc<Vec<CollectionItem>>>,
}

impl ListSource for Rows {
    fn len(&self) -> usize {
        self.total
    }

    fn revision(&self) -> u64 {
        self.sequence
    }

    fn get(&self, index: usize) -> Option<Data> {
        let index = index as u64;
        let item = self
            .pages
            .get(&(index / PAGE))?
            .get((index % PAGE) as usize)?;
        Some(Data::map([
            ("id", item.id.to_string().into()),
            ("kind", item.kind.to_string().into()),
            ("label", item.label.clone().into()),
            (
                "size",
                item.size.map_or(Data::Nil, |size| (size as i64).into()),
            ),
            ("modified", item.modified.map_or(Data::Nil, Into::into)),
        ]))
    }
}
