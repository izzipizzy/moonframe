//! Exercise the actual Cabinet modules with native rows and inspect provider messages.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use {
    crate::{Provider, dir::scan},
    moonframe_core::{AppLayer, Data, Roots, Workspace},
    std::{fs, path::Path},
};

fn cabinet() -> Workspace {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roots = Roots::bundled(root.join("app"), vec![], AppLayer {
        path: root.join("examples/cabinet"),
        keep: vec![],
    });
    Workspace::open_with(roots, false, None)
}

/// Real Luau update + view work, excluding GPU presentation and input delivery.
pub(super) fn selection_times(snapshot: Data) -> (std::time::Duration, std::time::Duration) {
    let mut app = cabinet();
    app.set_host("fs", snapshot);
    messages(&mut app);
    let mut samples = Vec::new();
    for i in 0..42 {
        let start = std::time::Instant::now();
        app.send("browser", "browser", "move-down".into());
        let elapsed = start.elapsed();
        assert!(messages(&mut app).is_empty());
        if i >= 2 {
            samples.push(elapsed);
        }
    }
    samples.sort();
    (samples[20], samples[37])
}

fn messages(app: &mut Workspace) -> Vec<Data> {
    assert!(app.problems().is_empty(), "{:?}", app.problems());
    app.take_outbox()
        .into_iter()
        .filter(|(provider, ..)| provider == "fs")
        .map(|(_, _, msg)| msg)
        .collect()
}

#[test]
fn selection_stays_local_until_preview_and_filter_clears_destructive_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let file = path.join("one.txt");
    fs::write(&file, "one").unwrap();
    let mut provider = Provider {
        active: path.into(),
        home: path.into(),
        ..Provider::default()
    };
    provider
        .cache
        .store(path.into(), Ok(scan(path, || false).unwrap()));
    let mut app = cabinet();
    app.set_host("fs", provider.snapshot());
    messages(&mut app);
    app.send("browser", "browser", "move-down".into());
    assert!(messages(&mut app).is_empty());
    app.send("shell", "shell", "toggle-inspector".into());
    assert!(
        messages(&mut app)
            .iter()
            .any(|msg| msg.get("preview").and_then(Data::as_str) == file.to_str())
    );
    app.send(
        "shell",
        "shell",
        Data::map([("query", "".into()), ("value", "missing".into())]),
    );
    assert!(
        messages(&mut app)
            .iter()
            .any(|msg| msg.get("filter").and_then(Data::as_str) == Some("missing"))
    );
    app.send("browser", "browser", "trash-selected".into());
    assert!(messages(&mut app).is_empty());
}

#[test]
fn cabinet_tools_open_without_running_an_agent_or_granting_file_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("file.txt"), "example").unwrap();
    let mut provider = Provider {
        active: path.into(),
        home: path.into(),
        assistant: Some("assistant".into()),
        ..Provider::default()
    };
    provider
        .cache
        .store(path.into(), Ok(scan(path, || false).unwrap()));
    let mut app = cabinet();
    app.set_host("fs", provider.snapshot());
    app.send("shell", "shell", "tools".into());
    app.send("browser", "browser", "move-down".into());
    for tool in [
        "assistant",
        "developer",
        "media",
        "search",
        "history",
        "storage",
    ] {
        app.send("shell", "shell", Data::map([("tool", tool.into())]));
        assert!(app.problems().is_empty(), "{tool}: {:?}", app.problems());
        assert!(
            !app.take_outbox()
                .iter()
                .any(|(name, _, msg)| name == "acp" || msg.get("agent_mcp").is_some())
        );
        app.send("shell", "shell", "close-tool".into());
        messages(&mut app);
    }
    let forbidden = serde_json::json!({"trash":[path.join("file.txt")]});
    assert!(provider.apply_message("assistant", &forbidden).is_err());
    let stale = serde_json::json!({"agent_mcp":true,"scope":"/elsewhere"});
    assert!(provider.apply_message("assistant", &stale).is_err());
    assert!(!provider.agent.enabled());
}

#[test]
fn icons_request_only_rows_in_the_current_revision() {
    use std::{sync::mpsc, time::Duration};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let file = path.join("photo.png");
    image::RgbImage::new(40, 20).save(&file).unwrap();
    let mut provider = Provider {
        active: path.into(),
        home: path.into(),
        ..Provider::default()
    };
    provider.writers.insert("browser".to_owned());
    let (send, recv) = mpsc::channel();
    provider.viewport.configure(path.join("cache"), send);
    provider
        .cache
        .store(path.into(), Ok(scan(path, || false).unwrap()));
    let snapshot = provider.snapshot();
    provider.last = Some(snapshot.clone());
    let mut app = cabinet();
    app.set_host("fs", snapshot);
    app.send("shell", "shell", Data::map([("mode", "icons".into())]));
    messages(&mut app);
    app.send(
        "browser",
        "browser",
        Data::map([
            ("viewport", "icons".into()),
            ("cols", 4_i64.into()),
            ("tile", 96_i64.into()),
            ("first", 1_i64.into()),
            ("last", 2_i64.into()),
        ]),
    );
    let request = moonframe_providers::to_json(&messages(&mut app).pop().unwrap());
    let mut stale = request.clone();
    stale["thumbs"]["revision"] = serde_json::json!(-1);
    assert!(!provider.apply_message("browser", &stale).unwrap());
    assert!(provider.apply_message("browser", &request).unwrap());
    assert!(matches!(
        recv.recv_timeout(Duration::from_secs(5)),
        Ok(crate::workers::Event::Thumbnails)
    ));
    provider.viewport.collect();
    let output = provider
        .viewport
        .images
        .get(file.to_str().unwrap())
        .unwrap()
        .as_str()
        .unwrap();
    assert!(Path::new(output).starts_with(path.join("cache")));
    assert!(image::open(output).is_ok());
    app.set_host("fs", provider.snapshot());
    assert!(
        messages(&mut app).is_empty(),
        "completion created a request loop"
    );
}

#[test]
fn all_modes_render_large_virtual_directories() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("file.txt"), "example").unwrap();
    let mut provider = Provider {
        active: path.into(),
        home: path.into(),
        ..Provider::default()
    };
    let mut entries = Vec::new();
    let template = scan(path, || false).unwrap().pop().unwrap();
    for i in 0..10_000 {
        let mut entry = template.clone();
        entry.name = format!("file-{i}.txt");
        entry.folded.clone_from(&entry.name);
        entry.path = path.join(&entry.name).to_string_lossy().into_owned();
        entries.push(entry);
    }
    provider.cache.store(path.into(), Ok(entries));
    let mut app = cabinet();
    app.set_host("fs", provider.snapshot());
    for mode in ["list", "icons", "columns", "gallery"] {
        app.send("shell", "shell", Data::map([("mode", mode.into())]));
        messages(&mut app);
    }
}
