//! Sidebar favorites, mounted volumes, and disk space for `moonframe-fs`.

#[cfg(target_os = "macos")]
use std::fs;
use {
    crate::dir::format_size,
    serde_json::{Value, json},
    std::{
        env,
        path::{Path, PathBuf},
    },
};

pub(crate) fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub(crate) fn locations(home: &Path) -> Value {
    let mut favorites = Vec::new();
    let user_name = home
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Home")
        .to_owned();

    let candidates: &[(&str, PathBuf, &str)] = &[
        #[cfg(target_os = "macos")]
        (
            "Applications",
            PathBuf::from("/Applications"),
            "layout-grid",
        ),
        ("Downloads", home.join("Downloads"), "circle-arrow-down"),
        ("Desktop", home.join("Desktop"), "monitor"),
        ("Documents", home.join("Documents"), "file-text"),
    ];

    for (label, path, icon) in candidates {
        if path.is_dir() {
            favorites.push(json!({
                "name": label,
                "path": path.to_string_lossy(),
                "icon": icon,
            }));
        }
    }

    let volumes = mounted_volumes(home, &user_name);
    let tags = json!([
        { "name": "Red", "color": "#ff453a" },
        { "name": "Orange", "color": "#ff9f0a" },
        { "name": "Yellow", "color": "#ffd60a" },
        { "name": "Green", "color": "#30d158" },
        { "name": "Blue", "color": "#0a84ff" },
        { "name": "Purple", "color": "#bf5af2" },
    ]);

    json!({
        "favorites": favorites,
        "volumes": volumes,
        "tags": tags,
    })
}

#[cfg(target_os = "macos")]
fn is_system_volume(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with("Backups of ")
        || name.starts_with("com.apple.")
        || name.starts_with("Update")
        || matches!(name, "Recovery" | "Preboot" | "VM" | "TimeMachine")
}

fn mounted_volumes(home: &Path, user_name: &str) -> Vec<Value> {
    let mut list = Vec::new();
    list.push(json!({
        "name": user_name,
        "path": home.to_string_lossy(),
        "icon": "house",
        "free_label": "",
    }));

    let root = Path::new("/");
    let root_name = if cfg!(target_os = "macos") {
        "Macintosh HD"
    } else {
        "Root"
    };
    list.push(json!({
        "name": root_name,
        "path": "/",
        "icon": "hard-drive",
        "free_label": available_space_label(root),
    }));

    #[cfg(target_os = "macos")]
    if let Ok(read) = fs::read_dir("/Volumes") {
        let mut extras: Vec<(String, PathBuf)> = read
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if is_system_volume(&name) {
                    return None;
                }
                // Skip the symlink to `/` (Macintosh HD), already listed above.
                if fs::canonicalize(&path).ok().as_deref() == Some(Path::new("/")) {
                    return None;
                }
                if path.is_dir() {
                    Some((name, path))
                } else {
                    None
                }
            })
            .collect();
        extras.sort_by_key(|a| a.0.to_ascii_lowercase());
        for (name, path) in extras {
            list.push(json!({
                "name": name,
                "path": path.to_string_lossy(),
                "icon": "disc",
                "free_label": available_space_label(&path),
            }));
        }
    }

    let trash = crate::ops::default_trash_dir(home);
    if trash.is_dir() {
        list.push(json!({
            "name": "Trash",
            "path": trash.to_string_lossy(),
            "icon": "trash-2",
            "free_label": "",
        }));
    }

    list
}

/// Free disk space on `path`, formatted for the status bar.
pub(crate) fn available_space_label(path: &Path) -> String {
    available_bytes(path)
        .map(|bytes| format!("{} available", format_size(bytes)))
        .unwrap_or_default()
}

#[cfg(unix)]
fn available_bytes(path: &Path) -> Option<u64> {
    let output = std::process::Command::new("df")
        .arg("-k")
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().nth(1)?;
    let kib: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(kib.saturating_mul(1024))
}

#[cfg(not(unix))]
fn available_bytes(_path: &Path) -> Option<u64> {
    None
}
