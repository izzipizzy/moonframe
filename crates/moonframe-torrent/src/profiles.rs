//! Local profile state, including private feed addresses.
use {
    serde_json::Value,
    sha2::{Digest, Sha256},
    std::{
        fs,
        io::{self, Write},
        path::Path,
        sync::atomic::{AtomicU64, Ordering},
    },
};

pub(crate) fn id(url: &str) -> String {
    Sha256::digest(url)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn load(file: &Path, default: Value) -> Result<Value, String> {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| format!("Invalid settings at {}", file.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(default),
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn save(file: &Path, value: &Value) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = file.with_extension(format!("{}.{sequence}.tmp", std::process::id()));
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = out.write_all(value.to_string().as_bytes());
    drop(out);
    result.and_then(|()| fs::rename(&tmp, file)).map_err(|e| {
        let _ = fs::remove_file(tmp);
        e.to_string()
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::profiles,
        serde_json::json,
        std::{env, fs, thread},
    };

    #[test]
    fn concurrent_saves_publish_complete_private_profiles() {
        let dir = env::temp_dir().join(format!("riptide-profiles-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("profiles.json");
        thread::scope(|scope| {
            for i in 0..8 {
                let path = &file;
                scope.spawn(move || profiles::save(path, &json!({"id": i})).unwrap());
            }
        });
        let saved = profiles::load(&file, json!(null)).unwrap();
        assert!((0..8).any(|i| saved == json!({"id": i})));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
