//! The snapshot the provider shares with agent servers: plain, bounded and
//! free of anything the user's Cabinet does not show (hidden entries are
//! left out unless the user shows them).

use {
    crate::dir::Entry,
    serde_json::{Value, json},
    std::{
        sync::Arc,
        time::{SystemTime, UNIX_EPOCH},
    },
};

/// Most entries kept per folder and in all, so a share stays small.
pub const MOST_PER_DIR: usize = 20_000;
pub const MOST_TOTAL: usize = 60_000;
/// Most folders shared (the provider watches at most five).
pub const MOST_DIRS: usize = 8;
/// Largest snapshot file a server will read.
pub const MOST_BYTES: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub symlink: bool,
    pub hidden: bool,
    pub ext: Option<String>,
    pub kind: String,
    pub size: Option<u64>,
    pub modified: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub path: String,
    pub error: Option<String>,
    pub loading: bool,
    pub truncated: bool,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub updated: u64,
    pub active: String,
    pub folders: Vec<Folder>,
}

/// One watched folder as the provider holds it; `entries` is `None` while
/// it has not been read.
pub(crate) struct DirInput {
    pub path: std::path::PathBuf,
    pub entries: Option<Arc<Vec<Entry>>>,
    pub error: Option<String>,
}

pub(crate) struct Input {
    pub active: std::path::PathBuf,
    pub show_hidden: bool,
    pub dirs: Vec<DirInput>,
}

fn secs(time: Option<SystemTime>) -> u64 {
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

impl Snapshot {
    pub fn build(input: &Input) -> Self {
        let mut left = MOST_TOTAL;
        let folders = input
            .dirs
            .iter()
            .take(MOST_DIRS)
            .map(|dir| {
                let mut folder = Folder {
                    path: dir.path.to_string_lossy().into_owned(),
                    error: dir.error.clone(),
                    loading: dir.entries.is_none() && dir.error.is_none(),
                    ..Folder::default()
                };
                let visible = dir
                    .entries
                    .iter()
                    .flat_map(|e| e.iter())
                    .filter(|e| input.show_hidden || !e.hidden);
                let room = left.min(MOST_PER_DIR);
                for entry in visible {
                    if folder.items.len() >= room {
                        folder.truncated = true;
                        break;
                    }
                    folder.items.push(Item {
                        name: entry.name.clone(),
                        dir: entry.dir,
                        symlink: entry.symlink,
                        hidden: entry.hidden,
                        ext: entry.extension.clone(),
                        kind: entry.kind.clone(),
                        size: entry.size,
                        modified: secs(entry.modified),
                    });
                }
                left -= folder.items.len();
                folder
            })
            .collect();
        Self {
            updated: secs(Some(SystemTime::now())),
            active: input.active.to_string_lossy().into_owned(),
            folders,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let folders: Vec<Value> = self
            .folders
            .iter()
            .map(|f| {
                let items: Vec<Value> = f
                    .items
                    .iter()
                    .map(|i| {
                        json!([
                            i.name, i.dir, i.symlink, i.hidden, i.ext, i.kind, i.size, i.modified
                        ])
                    })
                    .collect();
                json!({"path": f.path, "error": f.error, "loading": f.loading,
                       "truncated": f.truncated, "items": items})
            })
            .collect();
        json!({"version": 1, "updated": self.updated, "active": self.active, "folders": folders})
            .to_string()
            .into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        if v["version"] != 1 {
            return None;
        }
        let mut folders = Vec::new();
        for f in v["folders"].as_array()?.iter().take(MOST_DIRS) {
            let mut folder = Folder {
                path: f["path"].as_str()?.to_owned(),
                error: f["error"].as_str().map(str::to_owned),
                loading: f["loading"].as_bool().unwrap_or(false),
                truncated: f["truncated"].as_bool().unwrap_or(false),
                items: Vec::new(),
            };
            for row in f["items"].as_array()?.iter().take(MOST_PER_DIR) {
                let r = row.as_array()?;
                folder.items.push(Item {
                    name: r.first()?.as_str()?.to_owned(),
                    dir: r.get(1)?.as_bool()?,
                    symlink: r.get(2)?.as_bool()?,
                    hidden: r.get(3)?.as_bool()?,
                    ext: r.get(4)?.as_str().map(str::to_owned),
                    kind: r.get(5)?.as_str()?.to_owned(),
                    size: r.get(6)?.as_u64(),
                    modified: r.get(7)?.as_u64()?,
                });
            }
            folders.push(folder);
        }
        Some(Self {
            updated: v["updated"].as_u64()?,
            active: v["active"].as_str()?.to_owned(),
            folders,
        })
    }
}
