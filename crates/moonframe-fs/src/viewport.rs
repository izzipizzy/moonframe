//! Project a bounded range of the last published listing into image requests.
//! The mod supplies row numbers, never source or destination paths.
use {
    crate::{
        listing::Cache,
        thumbs::{Engine, is_supported_extension as picture},
        workers::Event,
    },
    moonframe_core::Data,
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
        self.parents.clear();
        if !self.sources.is_empty() {
            self.sources.clear();
            if let Some(engine) = &self.engine {
                engine.replace(Vec::new());
            }
        }
        self.images = Data::Nil;
        self.covers = Data::Nil;
    }

    pub fn request(&mut self, msg: &Value, dir: &Data, cache: &Cache) -> bool {
        if msg["revision"].as_i64() != dir.get("revision").and_then(Data::as_i64) {
            return false;
        }
        let Some(Data::VirtualList(rows)) = dir.get("entries") else {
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
            let Some(row) = rows.get(i) else {
                continue;
            };
            if row.get("symlink").and_then(Data::as_bool) != Some(false) {
                continue;
            }
            let Some(name) = row.get("path").and_then(Data::as_str) else {
                continue;
            };
            let path = Path::new(name);
            if row.get("dir").and_then(Data::as_bool) == Some(true) {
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
                        parents.insert(PathBuf::from(&child.path), name.to_owned());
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
        if self.sources == sources {
            return false;
        }
        if sources.is_empty() {
            self.clear();
            return true;
        }
        let Some((root, tx)) = self.config.as_ref() else {
            return false;
        };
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
        self.parents = parents;
        self.sources = sources;
        engine.replace(self.sources.clone());
        self.collect();
        true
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
