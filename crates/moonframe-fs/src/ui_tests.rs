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
