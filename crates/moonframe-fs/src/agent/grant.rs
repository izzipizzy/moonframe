//! Who may read the snapshot: a per-app folder (0700) holding the snapshot
//! and one token file per agent session. A session's server reads only
//! while its token file exists; opting out, closing the app or the
//! session's end removes it.

use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

/// A token nobody used within this long is dropped.
const IDLE: Duration = Duration::from_secs(12 * 3600);

static CURRENT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where app folders go: `$MOONFRAME_CABINET_MCP`, else the cache folder's
/// `moonframe/cabinet-mcp`.
pub fn root() -> PathBuf {
    if let Some(dir) = std::env::var_os("MOONFRAME_CABINET_MCP").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    cache.join("moonframe").join("cabinet-mcp")
}

pub fn own_dir() -> PathBuf {
    root().join(format!("app-{}", std::process::id()))
}

pub(super) fn set_current(dir: Option<PathBuf>) {
    if let Ok(mut c) = CURRENT.lock() {
        *c = dir;
    }
}

pub(super) fn current() -> Option<PathBuf> {
    CURRENT.lock().ok().and_then(|c| c.clone())
}

pub fn sessions(dir: &Path) -> PathBuf {
    dir.join("sessions")
}

pub fn snapshot_path(dir: &Path) -> PathBuf {
    dir.join("snapshot.json")
}

pub fn private_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut file = o.open(&tmp)?;
    file.write_all(bytes)?;
    drop(file);
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A token is 32 lowercase hex digits and nothing else, so it cannot name
/// another path.
pub fn valid_token(token: &str) -> bool {
    token.len() == 32
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn random_token() -> Option<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Mints a token for one session under `dir`.
pub fn mint(dir: &Path) -> Option<String> {
    let token = random_token()?;
    let folder = sessions(dir);
    private_dir(&folder).ok()?;
    prune(&folder);
    write_private(&folder.join(&token), b"").ok()?;
    Some(token)
}

fn prune(folder: &Path) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > IDLE);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Whether `token` is still granted; a use keeps it fresh.
pub fn check(dir: &Path, token: &str) -> bool {
    if !valid_token(token) {
        return false;
    }
    let path = sessions(dir).join(token);
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&path) {
        let _ = f.set_modified(SystemTime::now());
    }
    true
}

pub fn revoke(dir: &Path, token: &str) {
    if valid_token(token) {
        let _ = std::fs::remove_file(sessions(dir).join(token));
    }
}

/// Removes every grant and the snapshot.
pub fn revoke_all(dir: &Path) {
    let _ = std::fs::remove_dir_all(sessions(dir));
    let _ = std::fs::remove_file(snapshot_path(dir));
}

/// Removes folders of apps that left without cleaning up.
pub fn sweep(root: &Path, keep: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let stale = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 3600));
        if stale && e.path() != keep && e.file_name().to_string_lossy().starts_with("app-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
