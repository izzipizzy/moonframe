#![allow(clippy::unwrap_used, clippy::expect_used)]

use {
    crate::Provider,
    moonframe_core::{AppLayer, Data, Roots, Workspace},
    moonframe_providers::{Event, Handle, Native, to_json},
    serde_json::{Value, json},
    std::{
        fs,
        path::Path,
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    },
};

fn make_provider_and_log(settings: Data) -> (Provider, Handle, Arc<Mutex<Vec<Data>>>) {
    let published = Arc::new(Mutex::new(Vec::new()));
    let events: moonframe_providers::Events = {
        let published = Arc::clone(&published);
        Arc::new(move |event| {
            if let Event::Published { data, .. } = event {
                published.lock().unwrap().push(data);
            }
        })
    };
    let host = Handle::new("diskmap", Path::new("."), settings, events);
    let mut provider = Provider::default();
    provider.start(&host).unwrap();
    (provider, host, published)
}

fn wait_until_ready(
    provider: &mut Provider,
    host: &Handle,
    published: &Arc<Mutex<Vec<Data>>>,
) -> (Data, Value) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        provider.tick(host);
        if provider.active.is_none()
            && let Some(last) = published.lock().unwrap().last().cloned()
            && last.get("state").and_then(Data::as_str) == Some("ready")
        {
            let json = to_json(&last);
            return (last, json);
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "scan did not reach ready state in time; last: {:?}",
        published.lock().unwrap().last()
    );
}

#[test]
fn idle_startup_scans_nothing_and_ticks_stay_quiet() {
    let settings = Data::map([("in_memory", Data::Bool(true))]);
    let (mut provider, host, published) = make_provider_and_log(settings);
    assert_eq!(published.lock().unwrap().len(), 1);
    let initial = to_json(&published.lock().unwrap()[0]);
    assert_eq!(initial["state"], "idle");
    assert_eq!(initial["available"], true);

    // Idle ticks must never publish.
    for _ in 0..5 {
        provider.tick(&host);
    }
    assert_eq!(published.lock().unwrap().len(), 1);
}

#[test]
fn scans_directory_computes_treemap_dedups_hardlinks_and_drills_down_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Create a nested structure including a Cargo project with a `target/` build dir
    // so `disktree-core::classify` flags it as reclaimable BuildOutput.
    let project = root.join("mycrate");
    fs::create_dir_all(project.join("target")).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname = \"mycrate\"\n",
    )
    .unwrap();
    fs::write(project.join("src/main.rs"), vec![b'a'; 8_192]).unwrap();
    fs::write(project.join("target/artifact.bin"), vec![b'b'; 65_536]).unwrap();

    // Also create a pair of hardlinks to verify hardlink deduplication.
    let links = root.join("links");
    fs::create_dir_all(&links).unwrap();
    let orig = links.join("data.bin");
    fs::write(&orig, vec![b'c'; 32_768]).unwrap();
    let _ = fs::hard_link(&orig, links.join("data-copy.bin"));

    let settings = Data::map([("in_memory", Data::Bool(true))]);
    let (mut provider, host, published) = make_provider_and_log(settings);

    provider.receive(
        &host,
        "diskmap",
        moonframe_providers::from_json(&json!({ "scan": root.to_string_lossy() })).unwrap(),
    );
    let (_, ready) = wait_until_ready(&mut provider, &host, &published);

    let canonical_root = root.canonicalize().unwrap();
    assert_eq!(ready["root"].as_str(), canonical_root.to_str());
    assert_eq!(ready["focus"].as_str(), canonical_root.to_str());

    // Treemap tiles from disktree_core::treemap::layout should be present and bounded in [0, 1].
    let tiles = ready["tiles"].as_array().expect("tiles list");
    assert!(!tiles.is_empty(), "expected laid out treemap tiles");
    for tile in tiles {
        let left = tile["left"].as_f64().unwrap();
        let top = tile["top"].as_f64().unwrap();
        let width = tile["width"].as_f64().unwrap();
        let height = tile["height"].as_f64().unwrap();
        assert!((0.0..=1.01).contains(&left), "left={left}");
        assert!((0.0..=1.01).contains(&top), "top={top}");
        assert!(width >= 0.0 && left + width <= 1.01, "w={width}");
        assert!(height >= 0.0 && top + height <= 1.01, "h={height}");
    }

    // Both allocated and apparent bytes should be populated, and hardlinks counted once.
    let apparent = ready["total"]["apparent"].as_u64().unwrap();
    // 65536 + 8192 + ~27 + 32768 (counted once, NOT 65536 for both links) ~= 106_523.
    assert!(
        (100_000..130_000).contains(&apparent),
        "expected hardlink-deduped apparent total ~106 KiB, got {apparent}"
    );

    // Drill into `mycrate` in memory: must stay ready immediately with zero active scan.
    let canonical_project = canonical_root.join("mycrate");
    provider.receive(
        &host,
        "diskmap",
        moonframe_providers::from_json(&json!({ "focus": canonical_project.to_string_lossy() }))
            .unwrap(),
    );
    assert!(
        provider.active.is_none(),
        "drilling inside scanned root should not start a new scan"
    );
    let drilled = to_json(published.lock().unwrap().last().unwrap());
    assert_eq!(drilled["focus"].as_str(), canonical_project.to_str());
    assert_eq!(drilled["breadcrumbs"].as_array().unwrap().len(), 2);

    // Inside `mycrate`, `target` beside `Cargo.toml` must be classified as reclaimable build output.
    let nodes = drilled["nodes"].as_array().expect("nodes");
    let target_node = nodes
        .iter()
        .find(|n| n["name"].as_str() == Some("target"))
        .expect("target node");
    assert_eq!(target_node["reclaimable"], true);
    assert_eq!(target_node["reclaim_kind"], "build_output");

    // Switching metric to apparent and toggling depth runs in memory.
    provider.receive(
        &host,
        "diskmap",
        moonframe_providers::from_json(&json!({ "metric": "apparent", "max_depth": 1 })).unwrap(),
    );
    assert!(provider.active.is_none());
    let switched = to_json(published.lock().unwrap().last().unwrap());
    assert_eq!(switched["metric"], "apparent");
    assert_eq!(switched["max_depth"], 1);

    // Closing returns to idle and stops any work.
    provider.receive(&host, "diskmap", Data::from("close"));
    let closed = to_json(published.lock().unwrap().last().unwrap());
    assert_eq!(closed["state"], "idle");
}

#[test]
fn persistent_redb_cache_serves_warm_hit_on_second_scan() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("workspace");
    fs::create_dir_all(&data_dir).unwrap();
    fs::write(data_dir.join("hello.txt"), vec![b'x'; 4096]).unwrap();

    let cache_path = dir.path().join("diskmap.redb");
    let settings = Data::map([(
        "cache_path",
        Data::from(cache_path.to_string_lossy().into_owned()),
    )]);
    let (mut provider, host, published) = make_provider_and_log(settings.clone());

    provider.receive(
        &host,
        "diskmap",
        moonframe_providers::from_json(&json!({ "scan": data_dir.to_string_lossy() })).unwrap(),
    );
    let (_, first) = wait_until_ready(&mut provider, &host, &published);
    assert_eq!(first["freshness"], "live");
    drop(provider);

    // Open a fresh provider pointing at the same redb cache: should serve a fresh cache hit.
    let (mut provider2, host2, published2) = make_provider_and_log(settings);
    provider2.receive(
        &host2,
        "diskmap",
        moonframe_providers::from_json(&json!({ "scan": data_dir.to_string_lossy() })).unwrap(),
    );
    let (_, second) = wait_until_ready(&mut provider2, &host2, &published2);
    assert_eq!(second["freshness"], "fresh");
}

#[test]
fn cabinet_storage_map_mod_renders_diskmap_snapshot_without_errors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("Artwork")).unwrap();
    fs::write(root.join("Artwork/hero.png"), vec![1_u8; 16_384]).unwrap();
    fs::write(root.join("notes.txt"), vec![2_u8; 4_096]).unwrap();

    let settings = Data::map([("in_memory", Data::Bool(true))]);
    let (mut provider, host, published) = make_provider_and_log(settings);
    provider.receive(
        &host,
        "diskmap",
        moonframe_providers::from_json(&json!({ "scan": root.to_string_lossy() })).unwrap(),
    );
    let (snapshot, _) = wait_until_ready(&mut provider, &host, &published);

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roots = Roots::bundled(
        repo_root.join("app"),
        vec![],
        AppLayer {
            path: repo_root.join("examples/cabinet"),
            keep: vec![],
        },
    );
    let mut app = Workspace::open_with(roots, false, None);
    let canonical = root.canonicalize().unwrap();
    app.set_host(
        "fs",
        Data::map([("path", Data::from(canonical.to_string_lossy().into_owned()))]),
    );
    app.set_host("diskmap", snapshot);
    app.send("shell", "shell", Data::map([("tool", "storage".into())]));
    assert!(app.problems().is_empty(), "{:?}", app.problems());

    // Confirm the diskmap mod asked provider:diskmap to scan the active folder.
    let outbox = app.take_outbox();
    assert!(
        outbox.iter().any(|(provider, _, msg)| {
            provider == "diskmap" && msg.get("scan").and_then(Data::as_str) == canonical.to_str()
        }),
        "expected diskmap mod to request scan of active folder; outbox={outbox:?}"
    );

    // Toggle table mode and close cleanly.
    app.send(
        "diskmap",
        "diskmap",
        Data::map([("diskmap_table", Data::Bool(true))]),
    );
    assert!(app.problems().is_empty(), "{:?}", app.problems());
    app.send("shell", "shell", "close-tool".into());
    assert!(app.problems().is_empty(), "{:?}", app.problems());
}
