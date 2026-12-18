//! Native, read-only `app.files`. The provider thread receives requests,
//! a cancellable worker handles I/O, and the UI reads immutable snapshots.
// keep-sorted start
mod excludes;
mod rows;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
// keep-sorted end

use {
    crate::explorer::rows::Folder,
    moonframe_core::Data,
    moonframe_providers::{
        Handle, Mods, Native, Origin,
        latest::{Latest, Revision, Trigger},
    },
    notify::{RecommendedWatcher, RecursiveMode, Watcher},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    },
};

const MAX_OPEN: usize = 100;

/// Each explorer view is scoped to its verified window and sender so neither
/// another window nor another mod can overwrite or clear its folders or filter.
type ViewKey = (Origin, String);

#[derive(Default, Clone, PartialEq)]
struct View {
    sizes: bool,
    open: BTreeSet<String>,
    query: String,
}

#[derive(Default, Clone)]
struct Request {
    root: Option<PathBuf>,
    views: BTreeMap<ViewKey, View>,
    changes: u64,
}

#[derive(Default)]
struct Files {
    job: Option<Latest<Request>>,
    excludes: excludes::Rules,
    fallback: Arc<AtomicBool>,
    fixed: Option<PathBuf>,
    readers: Option<Mods>,
}

/// Follows the same project selection as the editor.
pub fn native() -> Box<dyn Native> {
    Box::new(Files::default())
}

/// Fix a headless preview to a single directory without process-wide settings.
pub fn at(path: &Path) -> Box<dyn Native> {
    Box::new(Files {
        fixed: Some(path.to_owned()),
        ..Files::default()
    })
}

impl Files {
    fn root(&self, host: &Handle) -> Option<PathBuf> {
        match &self.fixed {
            Some(path) => path.canonicalize().ok(),
            None => crate::project_root(host.dir(), moonframe_providers::project().as_deref()),
        }
    }

    fn may_request(&self, from: &str) -> bool {
        let Some(readers) = &self.readers else {
            return true;
        };
        // Only top-level allowed mods (`explorer`) or their app-global
        // instances (`explorer#<id>`, which `Instance::key` restricts to
        // `shell` and `editor` mounts) may request views. Any scoped mount
        // (`evil/explorer#<id>`) carries `/` and is refused.
        if from.contains('/') {
            return false;
        }
        let base = from.split('#').next().unwrap_or(from);
        readers.allows(base)
    }
}

impl Native for Files {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        self.readers = if self.fixed.is_none() || host.settings().get("readers").is_some() {
            Some(Mods::from_settings(host.settings(), "readers"))
        } else {
            None
        };
        let initial = Request {
            root: self.root(host),
            ..Request::default()
        };
        self.excludes = excludes::Rules::for_root(initial.root.as_deref());
        let mut index = Index::default();
        let host = host.clone();
        let mut last: Option<(Data, Revision)> = None;
        let fallback = self.fallback.clone();
        self.job = Some(
            Latest::start(
                "files",
                initial,
                move |request, rev, trigger| index.build(request, rev, trigger, &fallback),
                move |data, revision| {
                    if last
                        .as_ref()
                        .is_some_and(|(old, prior)| prior.accepted() && old == &data)
                    {
                        moonframe_core::perf::revision("unchanged", host.name(), revision.input());
                        return;
                    }
                    last = Some((data.clone(), revision.clone()));
                    host.publish_revision(data, revision);
                },
            )
            .map_err(|error| error.to_string())?,
        );
        Ok(())
    }

    fn tick(&mut self, host: &Handle) {
        if self.fallback.load(Ordering::Acquire) || self.excludes.changed() {
            self.receive(host, "", Data::Nil);
        }
    }

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        let Some(job) = &self.job else {
            return;
        };
        if from.is_empty() {
            if message.get("closed").and_then(Data::as_bool) == Some(true) {
                let origin = host.origin();
                job.trigger().update(|request| {
                    request.views.retain(|(window, _), _| *window != origin);
                });
                return;
            }
            let root = self.root(host);
            if self.excludes.root != root {
                self.excludes = excludes::Rules::for_root(root.as_deref());
            }
            job.trigger().invalidate(|request| {
                request.root = root;
                request.changes += 1;
            });
            return;
        }
        if !self.may_request(from) {
            return;
        }
        let text = |key| message.get(key).and_then(Data::as_str).unwrap_or_default();
        let key = (host.origin(), from.to_owned());
        let open = text("open")
            .split('\n')
            .filter(|p| !p.is_empty())
            .take(MAX_OPEN + 1)
            .map(String::from)
            .collect();
        let query = text("query").to_owned();
        let sizes = message.get("sizes").and_then(Data::as_bool) == Some(true);
        job.trigger().update(|request| {
            if message.get("open").is_none() {
                request.changes += 1;
            } else if !sizes && query.is_empty() && text("open").is_empty() {
                request.views.remove(&key);
            } else if request.views.len() < MAX_OPEN || request.views.contains_key(&key) {
                request.views.insert(key, View { open, query, sizes });
            }
        });
    }
}

#[derive(Default)]
struct Index {
    root: Option<PathBuf>,
    git: bool,
    sizes: bool,
    dirs: BTreeMap<String, Arc<Folder>>,
    filters: BTreeMap<ViewKey, (View, Data)>,
    changes: u64,
    watcher: Option<RecommendedWatcher>,
    watched: BTreeSet<PathBuf>,
}

fn unavailable() -> Data {
    Data::map([
        ("available", Data::Bool(false)),
        ("reason", Data::from("No readable project folder")),
    ])
}

fn resolve(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() {
        return Some(root.to_owned());
    }
    let dir = crate::joined(root, relative).ok()?.canonicalize().ok()?;
    crate::inside(root, &dir, relative).ok()?;
    dir.is_dir().then_some(dir)
}

impl Index {
    fn build(
        &mut self,
        request: Request,
        rev: &Revision,
        trigger: Trigger<Request>,
        fallback: &AtomicBool,
    ) -> Option<Data> {
        moonframe_core::perf::mark("index", "files");
        if self.root != request.root {
            *self = Self::default();
            self.root = request.root.clone();
            self.git = self
                .root
                .as_deref()
                .and_then(moonframe_providers::repository)
                .is_some();
        }
        let Some(root) = request.root else {
            fallback.store(true, Ordering::Release);
            return Some(unavailable());
        };
        let sizes = request.views.values().any(|view| view.sizes);
        let open = request
            .views
            .values()
            .flat_map(|v| v.open.iter())
            .collect::<BTreeSet<_>>();
        let partial = open.len() > MAX_OPEN;
        let mut wanted = BTreeMap::from([(String::new(), root.clone())]);
        for &name in open.iter().take(MAX_OPEN) {
            if let Some(path) = resolve(&root, name) {
                wanted.insert(name.clone(), path);
            }
        }
        if rev.cancelled() {
            return None;
        }
        self.watch(wanted.values().cloned().collect(), trigger, fallback);
        let count = self.dirs.len();
        self.dirs.retain(|name, _| wanted.contains_key(name));
        if count != self.dirs.len() {
            self.filters.clear();
        }
        for (name, path) in wanted {
            if rev.cancelled() {
                return None;
            }
            if self.changes == request.changes
                && (!sizes || self.sizes)
                && self.dirs.contains_key(&name)
            {
                continue;
            }
            match Folder::read(&root, &name, &path, self.git, sizes, rev) {
                Ok(folder) => {
                    if self.dirs.get(&name).is_none_or(|old| **old != folder) {
                        self.filters.clear();
                        self.dirs.insert(name, Arc::new(folder));
                    }
                },
                Err(_) if rev.cancelled() => return None,
                Err(_) => {
                    if self.dirs.remove(&name).is_some() {
                        self.filters.clear();
                    }
                },
            }
        }
        moonframe_core::perf::mark("indexed", "files");
        self.changes = request.changes;
        self.sizes = sizes;
        if !self.dirs.contains_key("") {
            fallback.store(true, Ordering::Release);
            return Some(unavailable());
        }
        // Opening a single folder must not make Luau inspect every sibling.
        let mut expanded: BTreeMap<String, Vec<Data>> = BTreeMap::new();
        for path in open.into_iter().take(MAX_OPEN) {
            let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
            if let Some(index) = self
                .dirs
                .get(parent)
                .and_then(|dir| dir.directory_index(name))
            {
                expanded
                    .entry(parent.to_owned())
                    .or_default()
                    .push(Data::Integer((index + 1) as i64));
            }
        }
        let positions = expanded
            .into_iter()
            .map(|(name, mut rows)| {
                rows.sort_by_key(Data::as_i64);
                (name, Data::List(rows))
            })
            .collect();
        // Virtual lists compare by identity. Reusing the projection keeps a
        // redundant filesystem notification from invalidating every reader.
        self.filters
            .retain(|key, (view, _)| request.views.get(key) == Some(view));
        for (key, view) in request.views {
            if view.query.is_empty() || self.filters.contains_key(&key) {
                continue;
            }
            let matches = rows::matching(&self.dirs, &view.open, &view.query, rev)?;
            let data = Data::map([
                ("query", Data::String(view.query.clone())),
                ("rows", matches),
            ]);
            self.filters.insert(key, (view, data));
        }
        let mut filters = BTreeMap::new();
        let mut windows: BTreeMap<String, BTreeMap<String, Data>> = BTreeMap::new();
        for ((origin, owner), (_, data)) in &self.filters {
            match origin.window() {
                Some(id) => {
                    windows
                        .entry(id.to_string())
                        .or_default()
                        .insert(owner.clone(), data.clone());
                },
                None => {
                    filters.insert(owner.clone(), data.clone());
                },
            }
        }
        let name = if crate::home().as_ref() == Some(&root) {
            "~".to_owned()
        } else {
            root.file_name()
                .unwrap_or(root.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        let cwd = moonframe_providers::project()
            .filter(|_| std::env::var_os("MOONFRAME_FILES").is_none())
            .or_else(|| moonframe_providers::launch_dir().map(Path::to_owned))
            .unwrap_or_else(|| root.clone());
        let mut fields = BTreeMap::from([
            ("available".to_owned(), Data::Bool(true)),
            ("root".to_owned(), Data::String(name)),
            (
                "path".to_owned(),
                Data::String(root.to_string_lossy().into_owned()),
            ),
            (
                "cwd".to_owned(),
                Data::String(cwd.to_string_lossy().into_owned()),
            ),
            ("partial".to_owned(), Data::Bool(partial)),
            ("filters".to_owned(), Data::Map(filters)),
            ("expanded".to_owned(), Data::Map(positions)),
            (
                "dirs".to_owned(),
                Data::Map(
                    self.dirs
                        .iter()
                        .map(|(name, dir)| (name.clone(), dir.list()))
                        .collect(),
                ),
            ),
        ]);
        if !windows.is_empty() {
            fields.insert(
                "window_filters".to_owned(),
                Data::Map(
                    windows
                        .into_iter()
                        .map(|(id, map)| (id, Data::Map(map)))
                        .collect(),
                ),
            );
        }
        Some(Data::Map(fields))
    }

    fn watch(
        &mut self,
        paths: BTreeSet<PathBuf>,
        trigger: Trigger<Request>,
        fallback: &AtomicBool,
    ) {
        if self.watcher.is_none() {
            self.watcher =
                notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                    if event.is_ok_and(|event| event.kind.is_access()) {
                        return;
                    }
                    trigger.invalidate(|request| request.changes += 1);
                })
                .ok();
        }
        let Some(watcher) = &mut self.watcher else {
            fallback.store(true, Ordering::Release);
            return;
        };
        for path in self.watched.difference(&paths) {
            let _ = watcher.unwatch(path);
        }
        self.watched.retain(|path| paths.contains(path));
        for path in &paths {
            if !self.watched.contains(path)
                && watcher.watch(path, RecursiveMode::NonRecursive).is_ok()
            {
                self.watched.insert(path.clone());
            }
        }
        fallback.store(self.watched.len() != paths.len(), Ordering::Release);
    }
}
