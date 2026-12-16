//! Live file browser. `open_dir` and `watch` select folders; `sort`,
//! `descending`, `show_hidden` and `filter` change only the in-memory index.
//! `preview` is independent of directory reads. `writers` grants filesystem
//! access, including `open`, `mkdir`, `rename`, `duplicate`, `copy`, `move`
//! and `trash`. All publication happens on one coordinator, never a UI thread.

// keep-sorted start
mod agent;
mod clipboard;
mod dir;
mod listing;
mod locations;
mod ops;
mod preview;
#[cfg(test)]
mod tests;
pub mod thumbs;
#[cfg(test)]
mod ui_tests;
mod viewport;
mod watch;
mod workers;
// keep-sorted end

use {
    dir::{SortBy, expand_path},
    listing::{Cache, Options},
    locations::{home_dir, locations},
    moonframe_core::Data,
    moonframe_providers::{Handle, Native, from_json},
    ops::default_trash_dir,
    preview::open_default,
    serde_json::Value,
    std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
        sync::mpsc::Sender,
    },
    watch::DirWatcher,
    workers::{Event, Runtime, Transfer, Workers},
};

pub use clipboard::FileClipboard;

pub use agent::{
    Session as AgentSession, serve_stdio as serve_cabinet_stdio, session as agent_session,
};

/// The host supplies the same private image root that the renderer accepts.
pub fn with_images(images: PathBuf) -> Box<dyn Native> {
    with_file_clipboard(images, None)
}

/// Installs the host's file clipboard. Only the configured file-exchange
/// writer can request a paste or publish file URLs.
pub fn with_file_clipboard(
    images: PathBuf,
    board: Option<Box<dyn FileClipboard>>,
) -> Box<dyn Native> {
    Box::new(Runtime {
        images: Some(images),
        board,
        sender: None,
    })
}

pub fn native() -> Box<dyn Native> {
    Box::new(Runtime::default())
}

#[derive(Default)]
struct Provider {
    home: PathBuf,
    active: PathBuf,
    extra_paths: Vec<PathBuf>,
    writers: BTreeSet<String>,
    exchange: clipboard::Exchange,
    show_hidden: bool,
    sort: SortBy,
    descending: bool,
    query: String,
    cache: Cache,
    viewport: viewport::Viewport,
    agent: agent::Share,
    assistant: Option<String>,
    locations: Option<Data>,
    free: String,
    preview_path: Option<PathBuf>,
    preview_id: u64,
    preview: Option<Data>,
    last_error: Option<String>,
    watcher: Option<DirWatcher>,
    workers: Option<Workers>,
    scanning: Option<u64>,
    rescan: bool,
    transfers: usize,
    move_receipt: Option<Data>,
    last: Option<Data>,
}

impl Provider {
    fn start(&mut self, host: &Handle, tx: &Sender<Event>) {
        self.home = home_dir();
        self.assistant = host
            .settings()
            .get("assistant")
            .and_then(Data::as_str)
            .map(str::to_owned);
        if let Some(Data::List(list)) = host.settings().get("writers") {
            self.writers = list
                .iter()
                .filter_map(Data::as_str)
                .map(str::to_owned)
                .collect();
        }
        self.exchange.owner = host
            .settings()
            .get("file_exchange")
            .and_then(Data::as_str)
            .filter(|owner| self.writers.contains(*owner))
            .map(str::to_owned);
        self.active = host
            .settings()
            .get("start")
            .and_then(Data::as_str)
            .map(|raw| expand_path(raw, &self.home))
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| self.home.clone());
        self.workers = Some(Workers::new(tx));
        self.watcher = DirWatcher::new(tx.clone()).ok();
        self.navigate();
        self.locations = from_json(&locations(&self.home)).ok();
        self.publish(host);
    }

    fn watched_paths(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.active.clone()];
        for p in &self.extra_paths {
            if !paths.contains(p) {
                paths.push(p.clone());
            }
        }
        paths
    }

    fn navigate(&mut self) {
        let paths = self.watched_paths();
        self.cache.retain(&paths);
        if let Some(watcher) = &mut self.watcher {
            watcher.set_paths(&paths);
        }
        self.rescan = false;
        self.scanning = self.workers.as_ref().map(|w| w.scan(paths));
    }

    // A watcher burst during a scan needs at most one follow-up. Do not
    // cancel in-flight work on every event in a busy destination folder.
    fn refresh(&mut self) {
        if self.scanning.is_some() {
            self.rescan = true;
        } else {
            self.navigate();
        }
    }

    fn request_preview(&mut self, path: Option<PathBuf>, stepping: bool) {
        self.preview_id += 1;
        self.preview = None;
        self.preview_path = path;
        if let Some(w) = &self.workers {
            w.preview(self.preview_id, self.preview_path.clone(), stepping);
        }
    }

    fn snapshot(&mut self) -> Data {
        let mut dirs = Vec::new();
        let mut options = Options {
            sort: self.sort,
            descending: self.descending,
            show_hidden: self.show_hidden,
            query: self.query.clone(),
        };
        for path in self.watched_paths() {
            let key = path.to_string_lossy().into_owned();
            let data = self.cache.view(&path, &options).unwrap_or_else(|| {
                Data::map([("loading", true.into()), ("path", key.clone().into())])
            });
            dirs.push((key, data));
            options.query.clear(); // Ancestor columns must still show the route here.
        }
        Data::map([
            ("home", self.home.to_string_lossy().into_owned().into()),
            ("path", self.active.to_string_lossy().into_owned().into()),
            ("show_hidden", self.show_hidden.into()),
            ("sort", self.sort.as_str().into()),
            ("descending", self.descending.into()),
            ("filter", self.query.clone().into()),
            ("free_label", self.free.clone().into()),
            (
                "file_exchange",
                self.exchange.owner.clone().map_or(Data::Nil, Data::String),
            ),
            (
                "system_clipboard",
                (self.exchange.owner.is_some() && self.exchange.board.is_some()).into(),
            ),
            ("locations", self.locations.clone().unwrap_or(Data::Nil)),
            ("directories", Data::map(dirs)),
            ("thumbnails", self.viewport.images.clone()),
            ("covers", self.viewport.covers.clone()),
            ("agent_mcp", self.agent.enabled().into()),
            ("preview", self.preview.clone().unwrap_or(Data::Nil)),
            (
                "move_receipt",
                self.move_receipt.clone().unwrap_or(Data::Nil),
            ),
            ("transfers", (self.transfers as i64).into()),
            (
                "error",
                self.last_error.clone().map_or(Data::Nil, Data::String),
            ),
        ])
    }

    fn share_listing(&self) {
        if !self.agent.enabled() {
            return;
        }
        // Never include the user's home or other ancestor columns just because
        // they are visible in Miller view. Only share the opted-in folder.
        let raw = self.cache.raw(&self.active);
        self.agent.publish(agent::Input {
            active: self.active.clone(),
            show_hidden: false,
            dirs: vec![agent::DirInput {
                path: self.active.clone(),
                entries: raw.as_ref().map(|r| r.0.clone()),
                error: raw.and_then(|r| r.1),
            }],
        });
    }

    fn publish(&mut self, host: &Handle) {
        let data = self.snapshot();
        if self.last.as_ref() != Some(&data) {
            self.last = Some(data.clone());
            host.publish(data);
        }
    }

    fn handle(&mut self, host: &Handle, event: Event) {
        match event {
            Event::Message(from, msg) => match self.apply_message(&from, &msg) {
                Ok(false) => return,
                Ok(true) => {},
                Err(e) => self.last_error = Some(e),
            },
            Event::Changed => {
                if let Some(w) = &self.watcher {
                    w.acknowledge();
                }
                self.refresh();
                return;
            },
            Event::Thumbnails => self.viewport.collect(),
            Event::Partial(id, path, rows) if self.scanning == Some(id) => {
                if !self.cache.store_partial(path, rows) {
                    return;
                }
            },
            Event::Listing(id, path, rows, free) if self.scanning == Some(id) => {
                if path == self.active {
                    self.free = free;
                }
                let active = path == self.active;
                if self.cache.store(path, rows) && active {
                    self.viewport.clear();
                    self.share_listing();
                    if self.preview_path.is_some() {
                        self.request_preview(self.preview_path.clone(), false);
                    }
                }
            },
            Event::Scanned(id) if self.scanning == Some(id) => {
                self.scanning = None;
                if self.rescan {
                    self.navigate();
                }
                return;
            },
            Event::Preview(id, value) if id == self.preview_id => {
                self.preview = from_json(&value).ok()
            },
            Event::Transferred(result, receipt) => {
                if receipt.is_some() {
                    self.move_receipt = receipt;
                }
                self.transfers -= 1;
                if let Err(e) = result {
                    self.last_error = Some(e);
                }
                self.refresh();
            },
            _ => return, // superseded scan/preview
        }
        self.publish(host);
    }

    fn enqueue(&mut self, job: Transfer) -> Result<(), String> {
        self.workers
            .as_ref()
            .ok_or("filesystem not started")?
            .enqueue(job)?;
        self.transfers += 1;
        Ok(())
    }

    fn apply_message(&mut self, from: &str, msg: &Value) -> Result<bool, String> {
        let Some(obj) = msg.as_object() else {
            return Ok(false);
        };
        if let Some(enabled) = msg["agent_mcp"].as_bool() {
            if self.assistant.as_deref() != Some(from) {
                return Err("not an authorized assistant".into());
            }
            if enabled && msg["scope"].as_str().map(Path::new) != Some(self.active.as_path()) {
                return Err("folder changed before sharing".into());
            }
            self.agent.set_enabled(enabled);
            self.share_listing();
            return Ok(true);
        }
        if !self.writers.contains(from)
            && obj.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "sort" | "descending" | "show_hidden" | "filter" | "clear_error" | "refresh"
                )
            })
        {
            return Err(format!("mod `{from}` is not permitted to access files"));
        }
        if let Some(request) = obj.get("clipboard") {
            return self.clipboard_message(from, request);
        }
        if let Some(request) = obj.get("thumbs") {
            if request == false {
                self.viewport.clear();
                return Ok(true);
            }
            let dir = self
                .last
                .as_ref()
                .and_then(|fs| fs.get("directories"))
                .and_then(|dirs| dirs.get(self.active.to_str()?));
            return Ok(dir.is_some_and(|dir| self.viewport.request(request, dir, &self.cache)));
        }
        if obj.get("clear_error").and_then(Value::as_bool) == Some(true) {
            self.last_error = None;
        }
        let mut navigate = false;
        if let Some(path) = msg["open_dir"].as_str() {
            let next = expand_path(path, &self.home);
            if !next.is_dir() {
                return Err(format!("not a folder: {}", next.display()));
            }
            if self.active != next {
                self.agent.set_enabled(false);
            }
            self.viewport.clear();
            self.active = next;
            self.free.clear();
            self.request_preview(None, false);
            navigate = true;
        }
        if let Some(paths) = msg["watch"].as_array() {
            let paths: Vec<_> = paths
                .iter()
                .filter_map(Value::as_str)
                .take(6)
                .map(|s| expand_path(s, &self.home))
                .filter(|p| p.is_dir())
                .collect();
            if paths != self.extra_paths {
                self.extra_paths = paths;
                navigate = true;
            }
        }
        if navigate {
            self.navigate();
        }
        if let Some(hidden) = msg["show_hidden"].as_bool() {
            self.show_hidden = hidden;
        }
        if let Some(sort) = msg["sort"].as_str() {
            self.sort = SortBy::parse(Some(sort));
        }
        if let Some(desc) = msg["descending"].as_bool() {
            self.descending = desc;
        }
        if let Some(query) = msg["filter"].as_str() {
            self.query = query.to_owned();
        }
        if let Some(preview) = obj.get("preview") {
            let next = preview
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| expand_path(s, &self.home));
            let stepping = msg["stepping"].as_bool() == Some(true);
            if next != self.preview_path || (!stepping && next.is_some() && self.preview.is_none())
            {
                self.request_preview(next, stepping);
            }
        }
        if let Some(raw) = msg["open"].as_str() {
            open_default(&expand_path(raw, &self.home))?;
        }
        if msg["refresh"].as_bool() == Some(true) {
            self.locations = from_json(&locations(&self.home)).ok();
            self.refresh();
        }
        if let Some(mk) = msg["mkdir"].as_object() {
            let parent = mk
                .get("parent")
                .and_then(Value::as_str)
                .map(|s| expand_path(s, &self.home))
                .unwrap_or_else(|| self.active.clone());
            self.enqueue(Transfer::MakeFolder(
                parent,
                mk.get("name").and_then(Value::as_str).map(str::to_owned),
            ))?;
        }
        if let Some(rn) = msg["rename"].as_object() {
            let path = rn
                .get("path")
                .and_then(Value::as_str)
                .ok_or("rename requires path")?;
            let name = rn
                .get("name")
                .and_then(Value::as_str)
                .ok_or("rename requires name")?;
            self.enqueue(Transfer::Rename(
                expand_path(path, &self.home),
                name.to_owned(),
            ))?;
        }
        if let Some(redo) = msg["replay"].as_bool() {
            self.enqueue(Transfer::Replay(redo))?;
        }
        if let Some(raw) = msg["duplicate"].as_str() {
            self.enqueue(Transfer::Duplicate(expand_path(raw, &self.home)))?;
        }
        for key in ["copy", "drop", "move"] {
            if let Some(op) = msg[key].as_object() {
                let sources = path_list(op.get("sources"), &self.home);
                let dest = op
                    .get("dest_dir")
                    .and_then(Value::as_str)
                    .map(|s| expand_path(s, &self.home))
                    .unwrap_or_else(|| self.active.clone());
                if !sources.is_empty() {
                    if key == "copy" {
                        self.enqueue(Transfer::Copy(sources, dest))?;
                    } else if key == "drop" {
                        self.enqueue(Transfer::Drop(sources, dest))?;
                    } else {
                        let ticket = op.get("ticket").and_then(Value::as_u64);
                        if let Err(error) = self.enqueue(Transfer::Move(sources, dest, ticket)) {
                            self.move_receipt =
                                ticket.map(|id| workers::move_receipt(id, Vec::new()));
                            return Err(error);
                        }
                    }
                }
            }
        }
        let trash = path_list(obj.get("trash"), &self.home);
        if !trash.is_empty() {
            self.enqueue(Transfer::Trash(trash, default_trash_dir(&self.home)))?;
        }
        Ok(true)
    }
}

fn path_list(value: Option<&Value>, home: &Path) -> Vec<PathBuf> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| expand_path(s, home))
        .collect()
}
