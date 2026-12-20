//! Project a bounded range of the last published listing into image requests.
//! The mod supplies row numbers, never source or destination paths.
use {
    crate::{
        listing::Cache,
        thumbs::{Engine, is_supported_extension as picture},
        workers::Event,
    },
    moonframe_core::{Data, ListSource},
    serde_json::Value,
    std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::Sender,
        },
    },
};

const MAX_VISIBLE: usize = 192;

#[derive(Default)]
pub(super) struct Viewport {
    config: Option<(PathBuf, Sender<Event>)>,
    engine: Option<Engine>,
    pending: Arc<AtomicBool>,
    // The row and worker response can arrive in either order. Only an
    // exact match can add a selected image to the live thumbnail set.
    selected: Option<PathBuf>,
    preview: Option<(PathBuf, PathBuf)>,
    tiles: Vec<(PathBuf, u32)>,
    sources: Vec<(PathBuf, u32)>,
    parents: BTreeMap<PathBuf, String>,
    pub images: Data,
    pub covers: Data,
}

impl Viewport {
    pub fn configure(&mut self, root: PathBuf, tx: Sender<Event>) {
        self.config = Some((root.join("cabinet"), tx));
    }

    pub fn clear(&mut self) {
        self.selected = None;
        self.preview = None;
        self.clear_tiles();
    }

    pub fn clear_tiles(&mut self) {
        self.parents.clear();
        self.tiles.clear();
        self.submit();
    }

    pub fn preview(&mut self, image: Option<(PathBuf, PathBuf)>) {
        if self.preview != image {
            self.preview = image;
            self.submit();
        }
    }

    fn pinned(&self) -> Option<&(PathBuf, PathBuf)> {
        self.preview
            .as_ref()
            .filter(|(path, _)| self.selected.as_ref() == Some(path))
    }

    pub fn request(&mut self, msg: &Value, dir: &Data, cache: &Cache) -> bool {
        let Some(revision) = msg["revision"].as_u64() else {
            return false;
        };
        if dir.get("revision").and_then(Data::as_i64) != Some(revision as i64) {
            return false;
        }
        if let Some(row) = msg.get("selected") {
            // List can include expanded children, so use the exact published
            // order rather than the parent folder's flat projection.
            let Some(Data::VirtualList(rows)) = dir.get("entries") else {
                return false;
            };
            let selected = row
                .as_u64()
                .and_then(|n| n.checked_sub(1))
                .and_then(|n| usize::try_from(n).ok())
                .and_then(|i| rows.field(i, "path"))
                .and_then(|value| value.as_str().map(PathBuf::from));
            if selected == self.selected {
                return false;
            }
            let was_pinned = self.pinned().is_some();
            self.selected = selected;
            if !was_pinned && self.pinned().is_none() {
                return false;
            }
            self.submit();
            return true;
        }
        let Some(rows) = cache.projection(revision) else {
            return false;
        };
        let first = msg["first"].as_u64().unwrap_or_default().saturating_sub(1) as usize;
        let last = (msg["last"].as_u64().unwrap_or_default() as usize)
            .min(rows.len())
            .min(first.saturating_add(MAX_VISIBLE));
        let size =
            (msg["size"].as_u64().unwrap_or(128).clamp(32, 512) as u32 * 2).next_power_of_two();
        let mut sources = Vec::new();
        let mut parents = BTreeMap::new();
        for i in first..last {
            // Thumbnail demand needs neither Luau maps nor formatted labels.
            let Some(entry) = rows.entry(i) else {
                continue;
            };
            if entry.symlink {
                continue;
            }
            let path = Path::new(&entry.path);
            if entry.dir {
                // Only derive covers from previously visited folders. Never
                // recursively open children simply because a tile appeared.
                if let Some((items, None)) = cache.raw(path) {
                    for child in items
                        .iter()
                        .take(64)
                        .filter(|e| {
                            !e.dir && !e.symlink && !e.hidden && picture(Path::new(&e.path))
                        })
                        .take(3)
                    {
                        parents.insert(PathBuf::from(&child.path), entry.path.clone());
                    }
                }
            } else if picture(path) {
                sources.push((path.to_owned(), size));
            }
        }
        sources.extend(
            parents
                .keys()
                .take(MAX_VISIBLE.saturating_sub(sources.len()))
                .cloned()
                .map(|p| (p, 128)),
        );
        if self.tiles == sources && self.parents == parents {
            return false;
        }
        self.parents = parents;
        self.tiles = sources;
        self.submit();
        true
    }

    fn submit(&mut self) {
        let Some((root, tx)) = self.config.as_ref() else {
            return;
        };
        let mut sources = Vec::with_capacity(self.tiles.len() + 1);
        let pinned = self.pinned().map(|(_, target)| target);
        if let Some(target) = pinned {
            sources.push((target.clone(), 1024));
        }
        sources.extend(
            self.tiles
                .iter()
                .filter(|(path, _)| Some(path) != pinned)
                .take(MAX_VISIBLE - sources.len())
                .cloned(),
        );
        if self.sources == sources {
            self.collect();
            return;
        }
        if sources.is_empty() && self.engine.is_none() {
            return;
        }
        let engine = self.engine.get_or_insert_with(|| {
            let pending = self.pending.clone();
            let sender = tx.clone();
            let workers = std::thread::available_parallelism()
                .map_or(1, |n| n.get().saturating_sub(1).clamp(1, 6));
            Engine::new(workers, root.clone(), move || {
                if !pending.swap(true, Ordering::AcqRel) {
                    let _ = sender.send(Event::Thumbnails);
                }
            })
        });
        self.sources = sources;
        engine.replace(self.sources.clone());
        self.collect();
    }

    pub fn collect(&mut self) {
        self.pending.store(false, Ordering::Release);
        let Some(engine) = &self.engine else {
            return;
        };
        let mut images = BTreeMap::new();
        let mut covers = BTreeMap::<String, Vec<Data>>::new();
        for (source, _, output) in engine.ready() {
            let image = Data::String(output.to_string_lossy().into_owned());
            if let Some((path, target)) = self.pinned()
                && *target == source
            {
                images.insert(path.to_string_lossy().into_owned(), image.clone());
                if !self.tiles.iter().any(|(p, _)| *p == source) {
                    continue;
                }
            }
            if let Some(folder) = self.parents.get(&source) {
                covers.entry(folder.clone()).or_default().push(image);
            } else {
                images.insert(source.to_string_lossy().into_owned(), image);
            }
        }
        self.images = Data::Map(images);
        self.covers = Data::map(covers.into_iter().map(|(k, v)| (k, Data::List(v))));
    }
}
