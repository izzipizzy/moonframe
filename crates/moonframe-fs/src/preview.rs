//! Bounded file preview reading and OS default-app opening for `moonframe-fs`.

use {
    crate::dir::{format_size, format_time, kind_label},
    serde_json::{Value, json},
    std::{
        fs::{self, File},
        io::Read,
        path::{Path, PathBuf},
        process::{Command, Stdio},
    },
};

/// Maximum bytes read for a text preview so payloads remain small and snappy.
const MAX_PREVIEW_BYTES: usize = 32 * 1024;

pub(crate) fn read_preview(path: &Path) -> (Value, Option<PathBuf>) {
    let canonical = path.to_string_lossy().into_owned();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| canonical.clone());

    let sym_meta = fs::symlink_metadata(path).ok();
    let symlink = sym_meta
        .as_ref()
        .is_some_and(|meta| meta.file_type().is_symlink());
    let Some(meta) = fs::metadata(path).ok().or(sym_meta) else {
        return (
            json!({
                "path": canonical,
                "name": name,
                "error": "Item no longer exists",
            }),
            None,
        );
    };

    let dir = meta.is_dir();
    let ext = if dir {
        None
    } else {
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
    };
    let kind = kind_label(dir, symlink, ext.as_deref());
    let size = if dir {
        None
    } else {
        Some(meta.len())
    };
    let size_label = size.map(format_size).unwrap_or_else(|| "—".to_owned());
    let modified_label = meta
        .modified()
        .ok()
        .map(format_time)
        .unwrap_or_else(|| "—".to_owned());
    let created_label = meta
        .created()
        .ok()
        .map(format_time)
        .unwrap_or_else(|| "—".to_owned());

    let parent = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_owned());

    let is_regular = meta.file_type().is_file();
    // Only the selected item may resolve a link. Keep the original path for
    // display and send the target privately to the no-follow thumbnail decoder.
    let image = if is_regular && symlink {
        path.canonicalize().ok().filter(|target| {
            crate::thumbs::is_supported_extension(target)
                || crate::thumbs::is_supported_extension(path)
        })
    } else if is_regular && crate::thumbs::is_supported_extension(path) {
        Some(path.to_owned())
    } else {
        None
    };
    let is_image = image.is_some();
    // Only open regular files so FIFOs/named pipes, sockets, and device nodes
    // can never block the provider worker.
    let text = if is_regular && !is_image {
        read_text_snippet(path)
    } else {
        None
    };

    let preview_kind = if dir {
        "folder"
    } else if is_image {
        "image"
    } else if text.is_some() {
        "text"
    } else {
        "binary"
    };

    let item_count = if dir {
        // Never hold the preview worker behind a full enumeration of a huge
        // folder. Omit the optional count rather than report a partial total.
        const COUNT_LIMIT: usize = 512;
        fs::read_dir(path).ok().and_then(|rd| {
            let n = rd.take(COUNT_LIMIT + 1).count();
            (n <= COUNT_LIMIT).then_some(n)
        })
    } else {
        None
    };

    (
        json!({
            "path": canonical,
            "name": name,
            "parent": parent,
            "dir": dir,
            "symlink": symlink,
            "kind": kind,
            "preview_kind": preview_kind,
            "size": size,
            "size_label": size_label,
            "modified_label": modified_label,
            "created_label": created_label,
            "item_count": item_count,
            "text": text,
        }),
        image,
    )
}

fn read_text_snippet(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(4096);
    file.by_ref()
        .take(MAX_PREVIEW_BYTES as u64)
        .read_to_end(&mut buf)
        .ok()?;
    // Reject binary files containing NUL bytes.
    if buf.contains(&0) {
        return None;
    }
    let text = String::from_utf8(buf).ok()?;
    Some(text)
}

/// Open `path` with the operating system's default application.
pub(crate) fn open_default(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("not found: {}", path.display()));
    }
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path);
        c
    };

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|problem| format!("opening {}: {problem}", path.display()))
}
