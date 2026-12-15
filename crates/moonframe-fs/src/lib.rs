//! The `fs` native provider (`app.fs`): live local directory browsing,
//! sidebar locations/volumes, bounded file previews, and opening files with
//! the OS default application.
//!
//! All filesystem reads and OS directory watching (`notify` / FSEvents) run
//! off the UI thread. Idle ticks publish nothing when no watched directory
//! has changed.
//!
//! Messages accepted (any combination of keys):
//! - `open_dir = "<path>"` — switch the active directory (supports `~`)
//! - `watch = { "<path>", ... }` — additional directories to keep fresh
//! - `show_hidden = true | false` — show or hide dotfiles
//! - `sort = "name" | "modified" | "size" | "kind"`, `descending = true | false`
//! - `preview = "<path>" | false` — load or clear metadata/text/image preview
//! - `open = "<path>"` — open a file or folder with the OS default app
//! - `refresh = true` — force a re-read of watched directories
//! - Write operations (require sender in `[settings] writers`):
//!   - `mkdir = { parent = "<path>", name? = "<name>" }`
//!   - `rename = { path = "<path>", name = "<name>" }`
//!   - `duplicate = "<path>"`
//!   - `copy = { sources = { ... }, dest_dir = "<path>" }`
//!   - `move = { sources = { ... }, dest_dir = "<path>" }`
//!   - `trash = { "<path>", ... }` — moves items to the OS Trash

// keep-sorted start
mod dir;
mod locations;
mod ops;
mod preview;
#[cfg(test)]
mod tests;
mod watch;
// keep-sorted end

use {
    dir::{SortBy, expand_path, read_directory},
    locations::{available_space_label, home_dir, locations},
    moonframe_core::Data,
    moonframe_providers::{Handle, Native, to_json},
    ops::{copy_into, default_trash_dir, duplicate, mkdir, move_into, rename, trash_items},
    preview::{open_default, read_preview},
    serde_json::{Map, Value, json},
    std::{collections::BTreeSet, path::PathBuf},
    watch::DirWatcher,
};

pub fn native() -> Box<dyn Native> {
    Box::new(Provider::default())
}

#[derive(Default)]
struct Provider {
    home: PathBuf,
    active: PathBuf,
    extra_paths: Vec<PathBuf>,
    writers: BTreeSet<String>,
    show_hidden: bool,
    sort: SortBy,
    descending: bool,
    preview_path: Option<PathBuf>,
    last_error: Option<String>,
    watcher: Option<DirWatcher>,
    last: Option<String>,
}

impl Provider {
    fn watched_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::with_capacity(1 + self.extra_paths.len());
        paths.push(self.active.clone());
        for p in &self.extra_paths {
            if !paths.contains(p) {
                paths.push(p.clone());
            }
        }
        paths
    }

    fn sync_watch(&mut self) {
        let paths = self.watched_paths();
        if let Some(watcher) = &mut self.watcher {
            watcher.set_paths(&paths);
        }
    }

    fn snapshot(&self) -> Value {
        let mut dirs = Map::new();
        for path in self.watched_paths() {
            let key = path.to_string_lossy().into_owned();
            let listing = read_directory(&path, self.show_hidden, self.sort, self.descending);
            dirs.insert(key, listing);
        }

        let preview = self
            .preview_path
            .as_deref()
            .map(read_preview)
            .unwrap_or(Value::Null);

        json!({
            "home": self.home.to_string_lossy(),
            "path": self.active.to_string_lossy(),
            "show_hidden": self.show_hidden,
            "sort": self.sort.as_str(),
            "descending": self.descending,
            "free_label": available_space_label(&self.active),
            "locations": locations(&self.home),
            "directories": Value::Object(dirs),
            "preview": preview,
            "error": self.last_error,
        })
    }

    fn publish(&mut self, host: &Handle, force: bool) {
        let value = self.snapshot();
        let line = value.to_string();
        if force || self.last.as_ref() != Some(&line) {
            host.publish_json(&value);
            self.last = Some(line);
        }
    }

    fn can_write(&self, from: &str) -> Result<(), String> {
        if self.writers.contains(from) {
            Ok(())
        } else {
            Err(format!("mod `{from}` is not permitted to access files"))
        }
    }

    fn apply_message(&mut self, from: &str, msg: &Value) -> Result<bool, String> {
        let Some(obj) = msg.as_object() else {
            return Ok(false);
        };
        let mut dirty = false;

        if let Some(path) = obj.get("open_dir").and_then(Value::as_str) {
            self.can_write(from)?;
            let next = expand_path(path, &self.home);
            if next.is_dir() {
                self.active = next;
                self.sync_watch();
                dirty = true;
            } else {
                return Err(format!("not a folder: {}", next.display()));
            }
        }

        if let Some(paths) = obj.get("watch").and_then(Value::as_array) {
            self.can_write(from)?;
            self.extra_paths = paths
                .iter()
                .filter_map(Value::as_str)
                .map(|raw| expand_path(raw, &self.home))
                .filter(|p| p.is_dir())
                .take(4)
                .collect();
            self.sync_watch();
            dirty = true;
        }

        if let Some(hidden) = obj.get("show_hidden").and_then(Value::as_bool)
            && self.show_hidden != hidden
        {
            self.show_hidden = hidden;
            dirty = true;
        }

        if let Some(sort_raw) = obj.get("sort").and_then(Value::as_str) {
            let next = SortBy::parse(Some(sort_raw));
            if self.sort != next {
                self.sort = next;
                dirty = true;
            }
        }

        if let Some(desc) = obj.get("descending").and_then(Value::as_bool)
            && self.descending != desc
        {
            self.descending = desc;
            dirty = true;
        }

        if let Some(preview) = obj.get("preview") {
            match preview {
                Value::String(raw) if !raw.is_empty() => {
                    self.can_write(from)?;
                    self.preview_path = Some(expand_path(raw, &self.home));
                    dirty = true;
                },
                Value::Bool(false) | Value::Null if self.preview_path.is_some() => {
                    self.preview_path = None;
                    dirty = true;
                },
                _ => {},
            }
        }

        if let Some(open_path) = obj.get("open").and_then(Value::as_str) {
            self.can_write(from)?;
            let target = expand_path(open_path, &self.home);
            open_default(&target)?;
        }

        if obj.get("refresh").and_then(Value::as_bool) == Some(true) {
            dirty = true;
        }

        if obj.get("clear_error").and_then(Value::as_bool) == Some(true)
            && self.last_error.take().is_some()
        {
            dirty = true;
        }

        if let Some(mk) = obj.get("mkdir").and_then(Value::as_object) {
            self.can_write(from)?;
            let parent = mk
                .get("parent")
                .and_then(Value::as_str)
                .map(|raw| expand_path(raw, &self.home))
                .unwrap_or_else(|| self.active.clone());
            let name = mk.get("name").and_then(Value::as_str);
            let created = mkdir(&parent, name)?;
            self.preview_path = Some(created);
            dirty = true;
        }

        if let Some(rn) = obj.get("rename").and_then(Value::as_object) {
            self.can_write(from)?;
            let path = rn
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "rename requires path".to_owned())?;
            let name = rn
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| "rename requires name".to_owned())?;
            let updated = rename(&expand_path(path, &self.home), name)?;
            self.preview_path = Some(updated);
            dirty = true;
        }

        if let Some(dup_path) = obj.get("duplicate").and_then(Value::as_str) {
            self.can_write(from)?;
            let created = duplicate(&expand_path(dup_path, &self.home))?;
            self.preview_path = Some(created);
            dirty = true;
        }

        if let Some(cp) = obj.get("copy").and_then(Value::as_object) {
            self.can_write(from)?;
            let sources = path_list(cp.get("sources"), &self.home);
            let dest = cp
                .get("dest_dir")
                .and_then(Value::as_str)
                .map(|raw| expand_path(raw, &self.home))
                .unwrap_or_else(|| self.active.clone());
            if !sources.is_empty() {
                copy_into(&sources, &dest)?;
                dirty = true;
            }
        }

        if let Some(mv) = obj.get("move").and_then(Value::as_object) {
            self.can_write(from)?;
            let sources = path_list(mv.get("sources"), &self.home);
            let dest = mv
                .get("dest_dir")
                .and_then(Value::as_str)
                .map(|raw| expand_path(raw, &self.home))
                .unwrap_or_else(|| self.active.clone());
            if !sources.is_empty() {
                move_into(&sources, &dest)?;
                self.preview_path = None;
                dirty = true;
            }
        }

        if let Some(trash_val) = obj.get("trash") {
            self.can_write(from)?;
            let paths = path_list(Some(trash_val), &self.home);
            if !paths.is_empty() {
                let trash_dir = default_trash_dir(&self.home);
                trash_items(&paths, &trash_dir)?;
                self.preview_path = None;
                dirty = true;
            }
        }

        Ok(dirty)
    }
}

fn path_list(value: Option<&Value>, home: &std::path::Path) -> Vec<PathBuf> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_str)
        .map(|raw| expand_path(raw, home))
        .collect()
}

impl Native for Provider {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        self.home = home_dir();
        if let Some(Data::List(list)) = host.settings().get("writers") {
            self.writers = list
                .iter()
                .filter_map(Data::as_str)
                .map(str::to_owned)
                .collect();
        }
        let initial = host
            .settings()
            .get("start")
            .and_then(|v| v.as_str())
            .map(|raw| expand_path(raw, &self.home))
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| self.home.clone());
        self.active = initial;
        self.watcher = DirWatcher::new().ok();
        self.sync_watch();
        self.publish(host, true);
        Ok(())
    }

    fn tick(&mut self, host: &Handle) {
        let changed = self.watcher.as_ref().is_some_and(DirWatcher::drain_changed);
        if changed {
            self.publish(host, false);
        }
    }

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        let json_msg = to_json(&message);
        match self.apply_message(from, &json_msg) {
            Ok(true) => {
                self.last_error = None;
                self.publish(host, false);
            },
            Ok(false) => {
                if self.last_error.take().is_some() {
                    self.publish(host, false);
                }
            },
            Err(problem) => {
                // Keep `app.fs` published instead of calling `host.fail`, so
                // routine user errors (missing path, rename collision) do not
                // blank out the browser.
                self.last_error = Some(problem);
                self.publish(host, false);
            },
        }
    }
}
