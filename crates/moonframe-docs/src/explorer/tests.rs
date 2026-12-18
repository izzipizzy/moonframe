use {
    super::*,
    moonframe_providers::{Event, Natives, Providers, Publish, to_json},
    std::{
        fs,
        sync::{Arc, mpsc},
        time::Duration,
    },
};

const TIMEOUT: Duration = Duration::from_secs(5);

fn next_published(events: &mpsc::Receiver<Event>) -> Data {
    loop {
        match events.recv_timeout(TIMEOUT).unwrap() {
            Event::Published { data, .. } => return data,
            Event::Newest { newest, .. } => {
                if let Some((data, _)) = newest.take_with_input() {
                    return data;
                }
            },
            Event::State { .. } => {},
            other => panic!("unexpected provider event: {other:?}"),
        }
    }
}

#[test]
fn project_root_never_falls_back_to_home() {
    if std::env::var_os("MOONFRAME_FILES").is_some()
        || moonframe_providers::launch_dir()
            .and_then(crate::repository)
            .is_some()
    {
        return;
    }
    let plain = tempfile::tempdir().unwrap();
    let provider_dir = plain.path().join("app/providers/files");
    fs::create_dir_all(&provider_dir).unwrap();
    assert_eq!(crate::project_root(&provider_dir, None), None);

    let (tx, rx) = mpsc::channel();
    let handle = Handle::new(
        "files",
        &provider_dir,
        Data::map([("readers", Data::List(vec!["explorer".into()]))]),
        Arc::new(move |event| {
            let _ = tx.send(event);
        }),
    );
    let mut files = native();
    files.start(&handle).unwrap();
    let published = next_published(&rx);
    assert_eq!(published.get("available"), Some(&Data::Bool(false)));
    assert!(published.get("dirs").is_none());
    assert!(published.get("path").is_none());
    assert!(published.get("cwd").is_none());
}

#[test]
fn untrusted_mods_cannot_hijack_or_clear_explorer_views() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    fs::write(root.path().join("src/needle.rs"), "fn main() {}").unwrap();
    fs::write(root.path().join("other.txt"), "hi").unwrap();

    let (tx, rx) = mpsc::channel();
    let settings = Data::map([("readers", Data::List(vec!["explorer".into()]))]);
    let handle = Handle::with_publish(
        "files",
        root.path(),
        settings,
        Arc::new(move |event| {
            let _ = tx.send(event);
        }),
        Publish::All,
    );
    let mut files = at(root.path());
    files.start(&handle).unwrap();
    let initial = next_published(&rx);
    assert_eq!(initial.get("available"), Some(&Data::Bool(true)));

    // Explorer opens `src` and filters for `needle`.
    files.receive(
        &handle,
        "explorer",
        Data::map([("open", Data::from("src")), ("query", Data::from("needle"))]),
    );
    let expanded = next_published(&rx);
    let json = to_json(&expanded);
    assert!(json["dirs"].get("src").is_some());
    assert_eq!(json["filters"]["explorer"]["query"], "needle");
    assert_eq!(
        json["filters"]["explorer"]["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // An untrusted mod tries to clear explorer's view by forging `owner = "explorer"`,
    // and tries to exhaust view slots from fake component senders.
    files.receive(
        &handle,
        "evil",
        Data::map([
            ("owner", Data::from("explorer")),
            ("open", Data::from("")),
            ("query", Data::from("")),
        ]),
    );
    for sender in [
        "evil/explorer#probe",
        "evil/explorer#main-2",
        "editor#fake/tab-view#main/explorer#probe",
        "explorer/sub#1",
    ] {
        files.receive(
            &handle,
            sender,
            Data::map([
                ("open", Data::from("src")),
                ("query", Data::from("other")),
                ("sizes", Data::Bool(true)),
            ]),
        );
    }
    for i in 0..=MAX_OPEN {
        files.receive(
            &handle,
            &format!("evil/comp#{i}"),
            Data::map([("open", Data::from("src")), ("query", Data::from("other"))]),
        );
    }
    // Even another allowed instance cannot spoof `"explorer"` via payload `owner`.
    files.receive(
        &handle,
        "explorer#tab",
        Data::map([
            ("owner", Data::from("explorer")),
            ("open", Data::from("")),
            ("query", Data::from("other")),
        ]),
    );
    let after = next_published(&rx);
    let json = to_json(&after);
    assert!(json["dirs"].get("src").is_some());
    assert!(json["dirs"]["src"][0].get("size").is_none());
    assert_eq!(json["filters"]["explorer"]["query"], "needle");
    assert_eq!(json["filters"]["explorer#tab"]["query"], "other");
    assert!(json["filters"].get("evil").is_none());
    assert!(json["filters"].get("evil/explorer#probe").is_none());
}

#[test]
fn separate_windows_keep_folders_and_filters_isolated_and_clean_up_on_close() {
    let app = tempfile::tempdir().unwrap();
    let manifest = app.path().join("providers/files");
    fs::create_dir_all(&manifest).unwrap();
    fs::write(
        manifest.join("provider.toml"),
        "kind = \"native\"\npublish = \"all\"\n[settings]\nreaders = [\"explorer\"]\n",
    )
    .unwrap();

    let data = tempfile::tempdir().unwrap();
    fs::create_dir(data.path().join("alpha")).unwrap();
    fs::create_dir(data.path().join("beta")).unwrap();
    fs::write(data.path().join("alpha/one.rs"), "1").unwrap();
    fs::write(data.path().join("beta/two.rs"), "2").unwrap();

    let path = data.path().to_owned();
    let mut natives = Natives::new();
    natives.insert("files".into(), Arc::new(move || at(&path)));
    let (tx, rx) = mpsc::channel();
    let mut providers = Providers::start_with(
        app.path().into(),
        app.path().join("build"),
        Arc::new(move |event| {
            let _ = tx.send(event);
        }),
        natives,
    );
    let initial = next_published(&rx);
    assert_eq!(initial.get("available"), Some(&Data::Bool(true)));

    // Both windows use the exact same Explorer instance key (`explorer#main-2`).
    providers
        .send_for(
            "files",
            "explorer#main-2",
            0,
            Data::map([("open", Data::from("alpha")), ("query", Data::from("one"))]),
        )
        .unwrap();
    let _ = next_published(&rx);

    providers
        .send_for(
            "files",
            "explorer#main-2",
            1,
            Data::map([("open", Data::from("beta")), ("query", Data::from("two"))]),
        )
        .unwrap();
    let both = to_json(&next_published(&rx));
    assert!(both["dirs"].get("alpha").is_some());
    assert!(both["dirs"].get("beta").is_some());
    assert_eq!(
        both["window_filters"]["0"]["explorer#main-2"]["query"],
        "one"
    );
    assert_eq!(
        both["window_filters"]["1"]["explorer#main-2"]["query"],
        "two"
    );

    // Clearing window 1 keeps window 0's open folder and filter intact.
    providers
        .send_for(
            "files",
            "explorer#main-2",
            1,
            Data::map([("open", Data::from("")), ("query", Data::from(""))]),
        )
        .unwrap();
    let after_clear = to_json(&next_published(&rx));
    assert!(after_clear["dirs"].get("alpha").is_some());
    assert!(after_clear["dirs"].get("beta").is_none());
    assert_eq!(
        after_clear["window_filters"]["0"]["explorer#main-2"]["query"],
        "one"
    );
    assert!(after_clear["window_filters"].get("1").is_none());

    // Closing window 0 cleans up its views.
    providers
        .send_for("files", "", 0, Data::map([("closed", Data::Bool(true))]))
        .unwrap();
    let after_close = to_json(&next_published(&rx));
    assert!(after_close["dirs"].get("alpha").is_none());
    assert!(after_close.get("window_filters").is_none());
}
