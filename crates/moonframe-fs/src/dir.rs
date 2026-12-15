//! Directory reading, metadata formatting, and sorting for `moonframe-fs`.

use {
    chrono::{DateTime, Local},
    serde_json::{Value, json},
    std::{
        cmp::Ordering,
        fs,
        path::{Path, PathBuf},
        time::SystemTime,
    },
};

/// Maximum entries returned for a single directory so payloads stay well under
/// the host's 10,000-value / 1 MiB provider publish limit (even with multiple
/// Miller columns watched concurrently).
pub(crate) const MAX_ENTRIES: usize = 400;

/// Maximum directory entries scanned before stopping so huge directories
/// cannot exhaust memory or stall the provider worker.
pub(crate) const MAX_SCAN: usize = 4000;

/// Sort field requested by the UI.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum SortBy {
    #[default]
    Name,
    Modified,
    Size,
    Kind,
}

impl SortBy {
    pub(crate) fn parse(raw: Option<&str>) -> Self {
        match raw {
            Some("modified") => Self::Modified,
            Some("size") => Self::Size,
            Some("kind") => Self::Kind,
            _ => Self::Name,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Modified => "modified",
            Self::Size => "size",
            Self::Kind => "kind",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) dir: bool,
    pub(crate) symlink: bool,
    pub(crate) hidden: bool,
    pub(crate) extension: Option<String>,
    pub(crate) kind: String,
    pub(crate) size: Option<u64>,
    pub(crate) size_label: String,
    pub(crate) modified: i64,
    pub(crate) modified_label: String,
}

impl Entry {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "path": self.path,
            "dir": self.dir,
            "symlink": self.symlink,
            "hidden": self.hidden,
            "extension": self.extension,
            "kind": self.kind,
            "size_label": self.size_label,
            "modified": self.modified,
            "modified_label": self.modified_label,
        })
    }
}

#[cfg(target_os = "macos")]
fn has_hidden_flag(meta: Option<&fs::Metadata>) -> bool {
    use std::os::macos::fs::MetadataExt as _;
    const UF_HIDDEN: u32 = 0x8000;
    meta.is_some_and(|m| m.st_flags() & UF_HIDDEN != 0)
}

#[cfg(not(target_os = "macos"))]
fn has_hidden_flag(_meta: Option<&fs::Metadata>) -> bool {
    false
}

/// Read, filter, and sort one directory.
pub(crate) fn read_directory(
    path: &Path,
    show_hidden: bool,
    sort: SortBy,
    descending: bool,
) -> Value {
    let canonical = path.to_string_lossy().into_owned();
    let read = match fs::read_dir(path) {
        Ok(read) => read,
        Err(problem) => {
            return json!({
                "path": canonical,
                "error": problem.to_string(),
                "total": 0,
                "truncated": false,
                "entries": [],
            });
        },
    };

    let mut entries = Vec::new();
    let mut scan_truncated = false;
    for item in read.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let dot_hidden = name.starts_with('.');
        if dot_hidden && !show_hidden {
            continue;
        }
        let item_path = item.path();
        let sym_meta = fs::symlink_metadata(&item_path).ok();
        let hidden = dot_hidden || has_hidden_flag(sym_meta.as_ref());
        if hidden && !show_hidden {
            continue;
        }
        if entries.len() >= MAX_SCAN {
            scan_truncated = true;
            break;
        }
        let symlink = sym_meta
            .as_ref()
            .is_some_and(|meta| meta.file_type().is_symlink());
        let meta = if symlink {
            fs::metadata(&item_path).ok().or(sym_meta)
        } else {
            sym_meta
        };
        let dir = meta.as_ref().is_some_and(|m| m.is_dir());
        let size = if dir {
            None
        } else {
            meta.as_ref().map(|m| m.len())
        };
        let extension = if dir {
            None
        } else {
            item_path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_lowercase)
        };
        let modified_time = meta.as_ref().and_then(|m| m.modified().ok());
        let modified = modified_time.map(epoch_seconds).unwrap_or(0);
        let kind = kind_label(dir, symlink, extension.as_deref());
        entries.push(Entry {
            name,
            path: item_path.to_string_lossy().into_owned(),
            dir,
            symlink,
            hidden,
            extension,
            kind,
            size,
            size_label: size.map(format_size).unwrap_or_else(|| "--".to_owned()),
            modified,
            modified_label: modified_time
                .map(format_time)
                .unwrap_or_else(|| "—".to_owned()),
        });
    }

    sort_entries(&mut entries, sort, descending);
    let total = entries.len();
    let truncated = scan_truncated || total > MAX_ENTRIES;
    if total > MAX_ENTRIES {
        entries.truncate(MAX_ENTRIES);
    }

    json!({
        "path": canonical,
        "error": Value::Null,
        "total": total,
        "truncated": truncated,
        "entries": entries.iter().map(Entry::to_json).collect::<Vec<_>>(),
    })
}

pub(crate) fn sort_entries(entries: &mut [Entry], sort: SortBy, descending: bool) {
    entries.sort_by(|a, b| {
        // Keep folders grouped ahead of files when sorting by name, matching
        // Finder's "Keep folders on top" feel, while still respecting direction
        // on the primary key.
        let primary = match sort {
            SortBy::Name => b.dir.cmp(&a.dir).then_with(|| cmp_ci(&a.name, &b.name)),
            SortBy::Modified => a
                .modified
                .cmp(&b.modified)
                .then_with(|| cmp_ci(&a.name, &b.name)),
            SortBy::Size => a
                .size
                .unwrap_or(0)
                .cmp(&b.size.unwrap_or(0))
                .then_with(|| cmp_ci(&a.name, &b.name)),
            SortBy::Kind => cmp_ci(&a.kind, &b.kind).then_with(|| cmp_ci(&a.name, &b.name)),
        };
        if descending {
            primary.reverse()
        } else {
            primary
        }
    });
}

fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase())
}

pub(crate) fn expand_path(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

pub(crate) fn epoch_seconds(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn format_time(time: SystemTime) -> String {
    let dt: DateTime<Local> = DateTime::from(time);
    let now = Local::now();
    let today = now.date_naive();
    let date = dt.date_naive();
    if date == today {
        dt.format("Today at %H:%M").to_string()
    } else if Some(date) == today.pred_opt() {
        dt.format("Yesterday at %H:%M").to_string()
    } else {
        dt.format("%-d %b %Y at %H:%M").to_string()
    }
}

pub(crate) fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub(crate) fn kind_label(dir: bool, symlink: bool, ext: Option<&str>) -> String {
    if symlink && dir {
        return "Alias Folder".to_owned();
    }
    if symlink {
        return "Alias".to_owned();
    }
    if dir {
        return "Folder".to_owned();
    }
    match ext {
        Some("md" | "markdown") => "Markdown Document".to_owned(),
        Some("txt") => "Plain Text".to_owned(),
        Some("rs") => "Rust Source".to_owned(),
        Some("luau" | "lua") => "Luau Script".to_owned(),
        Some("py") => "Python Script".to_owned(),
        Some("js" | "mjs" | "cjs") => "JavaScript".to_owned(),
        Some("ts" | "tsx") => "TypeScript".to_owned(),
        Some("json") => "JSON Document".to_owned(),
        Some("toml") => "TOML Document".to_owned(),
        Some("yaml" | "yml") => "YAML Document".to_owned(),
        Some("html" | "htm") => "HTML Document".to_owned(),
        Some("css") => "CSS Stylesheet".to_owned(),
        Some("sh" | "zsh" | "bash") => "Shell Script".to_owned(),
        Some("swift") => "Swift Source".to_owned(),
        Some("png") => "PNG Image".to_owned(),
        Some("jpg" | "jpeg") => "JPEG Image".to_owned(),
        Some("gif") => "GIF Image".to_owned(),
        Some("webp") => "WebP Image".to_owned(),
        Some("svg") => "SVG Image".to_owned(),
        Some("pdf") => "PDF Document".to_owned(),
        Some("mov" | "mp4" | "mkv" | "webm") => "Movie".to_owned(),
        Some("mp3" | "wav" | "m4a" | "flac" | "aac") => "Audio".to_owned(),
        Some("zip" | "tar" | "gz" | "xz" | "7z" | "dmg") => "Archive".to_owned(),
        Some("csv") => "CSV Document".to_owned(),
        Some("app") => "Application".to_owned(),
        Some(other) if !other.is_empty() => format!("{} File", other.to_ascii_uppercase()),
        _ => "Document".to_owned(),
    }
}
