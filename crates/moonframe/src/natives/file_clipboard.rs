//! AppKit file pasteboard for the native fs coordinator. Only a request
//! opens the general pasteboard. No polling or reads on the render thread.
use {
    moonframe_fs::FileClipboard,
    objc2::{
        rc::{Retained, autoreleasepool},
        runtime::ProtocolObject,
    },
    objc2_app_kit::{
        NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPasteboardWriting,
    },
    objc2_foundation::{NSArray, NSString, NSURL},
    std::path::PathBuf,
    url::Url,
};

pub(super) struct System;

impl FileClipboard for System {
    fn write(&self, paths: &[PathBuf], as_text: bool) -> Result<(), String> {
        autoreleasepool(|_| write(&NSPasteboard::generalPasteboard(), paths, as_text))
    }

    fn read(&self) -> Result<(isize, Vec<PathBuf>), String> {
        autoreleasepool(|_| read(&NSPasteboard::generalPasteboard()))
    }
}

#[allow(unsafe_code, reason = "AppKit's static pasteboard type constants")]
fn write(board: &NSPasteboard, paths: &[PathBuf], as_text: bool) -> Result<(), String> {
    let names = paths
        .iter()
        .map(|path| {
            path.to_str()
                .filter(|s| path.is_absolute() && !s.contains('\0'))
                .ok_or("Cannot represent this path on the clipboard")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if names.is_empty() {
        return Err("Nothing to copy".into());
    }
    let written = if as_text {
        let text = NSString::from_str(&names.join("\n"));
        board.clearContents();
        // SAFETY: AppKit's constant names the standard string type.
        board.setString_forType(&text, unsafe { NSPasteboardTypeString })
    } else {
        // fileURLWithPath can decompose Unicode before writing the URL.
        // Preserve the spelling supplied by the listing, including on a
        // mounted filesystem where these names can denote distinct files.
        let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = names
            .into_iter()
            .map(|name| {
                let encoded = Url::from_file_path(name).map_err(|()| "Invalid clipboard path")?;
                let url = NSURL::URLWithString(&NSString::from_str(encoded.as_str()))
                    .ok_or("Invalid clipboard URL")?;
                Ok::<_, &str>(ProtocolObject::from_retained(url))
            })
            .collect::<Result<_, _>>()?;
        let items = NSArray::from_retained_slice(&urls);
        board.clearContents();
        board.writeObjects(&items)
    };
    written
        .then_some(())
        .ok_or_else(|| "Could not write to the system clipboard".into())
}

#[allow(unsafe_code, reason = "AppKit's static pasteboard type constants")]
fn read(board: &NSPasteboard) -> Result<(isize, Vec<PathBuf>), String> {
    let generation = board.changeCount();
    // SAFETY: AppKit's constant names the standard file URL type.
    let file = unsafe { NSPasteboardTypeFileURL };
    let items = board.pasteboardItems().unwrap_or_default();
    let mut paths = Vec::new();
    for item in items.iter() {
        let Some(raw) = item.stringForType(file) else {
            continue;
        };
        let raw = raw.to_string();
        // The URL parser repairs relative file: URLs and strips control
        // characters. A file operation must never use a repaired path.
        if !raw
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:/"))
            || raw.contains(['\\', '\n', '\r', '\t'])
            || raw.ends_with(' ')
        {
            return Err("Invalid clipboard URL".into());
        }
        let url = Url::parse(&raw).map_err(|_| "Invalid clipboard URL")?;
        if url.scheme() != "file"
            || url.host_str().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("Clipboard contains an invalid or remote file URL".into());
        }
        let path = url
            .to_file_path()
            .map_err(|()| "Invalid clipboard file path")?;
        if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
            return Err("Invalid clipboard file path".into());
        }
        // Finder can publish a reference URL (/.file/id=…) instead of a
        // pathname. Resolve it at paste time, including after a rename.
        let native = NSURL::URLWithString(&NSString::from_str(&raw)).ok_or("Invalid file URL")?;
        paths.push(if native.isFileReferenceURL() {
            native
                .filePathURL()
                .and_then(|url| url.to_file_path())
                .ok_or("The copied file is no longer available")?
        } else {
            path
        });
    }
    if !paths.is_empty() && paths.len() != items.count() {
        return Err("Select only files to paste".into());
    }
    if board.changeCount() != generation {
        return Err("Clipboard changed during paste. Try again.".into());
    }
    Ok((generation, paths))
}

#[cfg(test)]
mod tests {
    use crate::natives::file_clipboard::{NSPasteboard, PathBuf, read, write};

    #[test]
    fn file_clipboard_round_trip_and_text_replacement() -> Result<(), String> {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let paths = [
            PathBuf::from("/tmp/Cabinet #1 %25.txt"),
            PathBuf::from("/tmp/é 東京"),
        ];
        write(&board, &paths, false)?;
        let (before, files) = read(&board)?;
        assert_eq!(files, paths);
        write(&board, &paths, true)?;
        let (after, files) = read(&board)?;
        let text = board.stringForType(&objc2_foundation::NSString::from_str(
            "public.utf8-plain-text",
        ));
        assert_eq!(
            text.ok_or("Missing plain text")?.to_string(),
            "/tmp/Cabinet #1 %25.txt\n/tmp/é 東京"
        );
        assert_ne!(before, after);
        assert!(files.is_empty());
        Ok(())
    }

    #[test]
    fn file_clipboard_resolves_finder_references_after_rename()
    -> Result<(), Box<dyn std::error::Error>> {
        use objc2_foundation::{NSString, NSURL};
        let dir = tempfile::tempdir()?;
        let original = dir.path().join("from");
        let renamed = dir.path().join("to");
        std::fs::write(&original, "abc")?;
        let reference = NSURL::from_file_path(&original)
            .and_then(|url| url.fileReferenceURL())
            .ok_or("No file reference")?;
        assert!(reference.isFileReferenceURL());
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        assert!(board.setString_forType(
            &*reference.absoluteString().ok_or("No URL")?,
            &NSString::from_str("public.file-url")
        ));
        std::fs::rename(&original, &renamed)?;
        let (_, paths) = read(&board)?;
        assert_eq!(paths, [renamed.canonicalize()?]);
        std::fs::remove_file(renamed)?;
        assert!(read(&board).is_err());
        Ok(())
    }

    #[test]
    fn file_clipboard_rejects_invalid_file_urls() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let ty = objc2_foundation::NSString::from_str("public.file-url");
        for url in [
            "https://example.org/a",
            "file://remote/tmp/a",
            "file:relative",
            "file:///tmp/a\nb",
            "file:///tmp/a%00b",
            "file:///tmp/a#b",
        ] {
            board.clearContents();
            assert!(board.setString_forType(&objc2_foundation::NSString::from_str(url), &ty));
            assert!(read(&board).is_err(), "{url}");
        }
    }

    /// A real named AppKit pasteboard, opened on the coordinator by name
    /// so this test never reads or changes the user's clipboard.
    struct PrivateBoard(String);

    impl moonframe_fs::FileClipboard for PrivateBoard {
        fn write(&self, paths: &[PathBuf], as_text: bool) -> Result<(), String> {
            objc2::rc::autoreleasepool(|_| {
                write(
                    &NSPasteboard::pasteboardWithName(&objc2_foundation::NSString::from_str(
                        &self.0,
                    )),
                    paths,
                    as_text,
                )
            })
        }

        fn read(&self) -> Result<(isize, Vec<PathBuf>), String> {
            objc2::rc::autoreleasepool(|_| {
                read(&NSPasteboard::pasteboardWithName(
                    &objc2_foundation::NSString::from_str(&self.0),
                ))
            })
        }
    }

    #[test]
    fn file_clipboard_transfers_and_rejects_a_second_move() -> Result<(), Box<dyn std::error::Error>>
    {
        use {
            moonframe_core::Data,
            moonframe_providers::{Event, Handle},
            std::{
                fs,
                sync::{Arc, mpsc},
                time::{Duration, Instant},
            },
        };
        let root = tempfile::tempdir()?;
        let src = root.path().join("source");
        let dest = root.path().join("destination");
        fs::create_dir(&src)?;
        fs::create_dir(&dest)?;
        let original = src.join("a #1");
        fs::write(&original, "copied")?;
        let board = NSPasteboard::pasteboardWithUniqueName();
        let mut provider = moonframe_fs::with_file_clipboard(
            root.path().join("images"),
            Some(Box::new(PrivateBoard(board.name().to_string()))),
        );
        let (tx, rx) = mpsc::channel();
        let settings = Data::map([
            ("start", src.to_string_lossy().into_owned().into()),
            ("writers", Data::List(vec!["browser".into()])),
            ("file_exchange", "browser".into()),
        ]);
        let host = Handle::new(
            "fs",
            root.path(),
            settings,
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        );
        provider.start(&host)?;
        let receive = |done: &dyn Fn(&Data) -> bool| -> Result<(), Box<dyn std::error::Error>> {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Event::Published { data, .. } =
                    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))?
                {
                    if done(&data) {
                        return Ok(());
                    }
                    if let Some(error) = data.get("error").and_then(Data::as_str) {
                        return Err(error.to_owned().into());
                    }
                }
            }
        };
        let send = |op| Data::map([("clipboard", op)]);
        provider.receive(
            &host,
            "browser",
            send(Data::map([
                ("action", "copy".into()),
                (
                    "paths",
                    Data::List(vec![original.to_string_lossy().into_owned().into()]),
                ),
            ])),
        );
        let target = Data::from(dest.to_string_lossy().into_owned());
        provider.receive(&host, "browser", Data::map([("open_dir", target.clone())]));
        let paste = |action: &str| {
            send(Data::map([
                ("action", Data::from(action)),
                ("destination", target.clone()),
            ]))
        };
        provider.receive(&host, "browser", paste("paste"));
        receive(&|data| {
            data.get("transfers").and_then(Data::as_i64) == Some(0) && dest.join("a #1").exists()
        })?;
        assert_eq!(fs::read_to_string(dest.join("a #1"))?, "copied");
        assert!(original.exists());
        let incoming = src.join("external");
        fs::write(&incoming, "moved")?;
        write(&board, std::slice::from_ref(&incoming), false)?;
        provider.receive(&host, "browser", paste("move"));
        receive(&|data| {
            data.get("transfers").and_then(Data::as_i64) == Some(0)
                && dest.join("external").exists()
        })?;
        assert!(!incoming.exists());
        fs::write(&incoming, "replacement")?;
        provider.receive(&host, "browser", paste("move"));
        receive(&|data| {
            data.get("error")
                .and_then(Data::as_str)
                .is_some_and(|err| err.contains("move was already requested"))
        })?;
        assert_eq!(fs::read_to_string(incoming)?, "replacement");
        Ok(())
    }
}
