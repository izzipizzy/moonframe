use {
    crate::{Data, Roots, ShellReload, TextOf, Workspace},
    std::{fs, path::Path, thread, time::Instant},
    tempfile::TempDir,
};

const FILE: &str = "mods/inbox/main.luau";
const OWNERS: [&str; 3] = ["inbox", "inbox#left", "inbox#right"];
const SOURCE: &str = r#"
local conversations = use "conversation-list"
local revision = "first"
return mod {
    init = function(previous, props)
        local topic = if props then props.topic else "base"
        return previous or { draft = "" }, {
            { to = "provider:audit", msg = topic .. "/" .. revision },
        }
    end,
    update = function(s, msg)
        s.selected = msg.select or s.selected
        s.draft = msg.draft or s.draft
    end,
    view = function(s, app, props)
        local topic = if props then props.topic else "base"
        return ui.column {
            ui.text(revision .. "/" .. topic .. "/" .. s.draft),
            conversations {
                list_id = "threads",
                conversations = app[topic] or {},
                selected = s.selected,
                action = "inbox.open",
            },
        }
    end,
}
"#;

fn project(catalogue: bool) -> TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("mods/inbox")).unwrap();
    fs::create_dir_all(root.join("mods/peer")).unwrap();
    fs::write(root.join(FILE), SOURCE).unwrap();
    fs::write(
        root.join("mods/peer/main.luau"),
        r#"return mod {
        view = function() return ui.text("peer") end
    }"#,
    )
    .unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod {
        view = function() return ui.row {
            ui.mount { "inbox", id = "left", props = { topic = "left" } },
            ui.mount { "inbox", id = "right", props = { topic = "right" } },
        } end
    }"#,
    )
    .unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    fs::create_dir(root.join("components")).unwrap();
    if catalogue {
        fs::copy(app.join("style.luau"), root.join("style.luau")).unwrap();
        for entry in fs::read_dir(app.join("components")).unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().is_some_and(|ext| ext == "luau") {
                fs::copy(
                    entry.path(),
                    root.join("components").join(entry.file_name()),
                )
                .unwrap();
            }
        }
    } else {
        for name in ["conversation-list", "avatar", "count-bubble"] {
            let path = format!("components/{name}.luau");
            fs::copy(app.join(&path), root.join(path)).unwrap();
        }
    }
    tmp
}

fn open(root: &Path) -> Workspace {
    let mut ws =
        Workspace::open_for_window(root, false, None, [("messaging".to_owned(), true)].into());
    for (topic, selected) in [("left", "a"), ("right", "b")] {
        let rows = ["a", "b"].map(|id| {
            Data::map([
                ("id", Data::from(id)),
                ("name", Data::from(id)),
                ("preview", Data::from(topic)),
            ])
        });
        ws.set_host(topic, Data::List(rows.into()));
        let owner = format!("inbox#{topic}");
        ws.send(
            &owner,
            &owner,
            Data::map([
                ("select", Data::from(selected)),
                ("draft", Data::from(topic)),
            ]),
        );
        assert_eq!(ws.list(&owner, "threads").unwrap().rows.len(), 2);
    }
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(ws.take_outbox().len(), OWNERS.len());
    ws
}

fn text(ws: &Workspace, owner: &str) -> String {
    ws.drawn_text(&TextOf::Mod(owner.to_owned())).unwrap()
}

fn compare(full: &mut Workspace, edited: &mut Workspace) -> Vec<(String, String, Data)> {
    for key in OWNERS {
        let a = full.slot(key).unwrap();
        let b = edited.slot(key).unwrap();
        assert_eq!(
            a.state().unwrap().unwrap(),
            b.state().unwrap().unwrap(),
            "{key}"
        );
        assert_eq!(a.view(), b.view(), "{key}");
        assert_eq!(
            a.error().map(ToString::to_string),
            b.error().map(ToString::to_string),
            "{key}"
        );
        assert_eq!(a.source(), b.source());
    }
    assert_eq!(full.take_requests(), edited.take_requests());
    let effects = edited.take_outbox();
    assert_eq!(full.take_outbox(), effects);
    effects
}

#[test]
fn installs_one_revision_with_live_state_and_props() {
    let dir = project(false);
    let mut full = open(dir.path());
    let mut edited = open(dir.path());
    let path = dir.path().join(FILE);
    fs::write(&path, SOURCE.replace("first", "second")).unwrap();
    let batch = edited.shell_loader();
    let job = thread::spawn(move || batch.prepare_edit(&path))
        .join()
        .unwrap()
        .unwrap();
    for ws in [&mut full, &mut edited] {
        ws.send(
            "inbox#left",
            "inbox#left",
            Data::map([("draft", Data::from("newer"))]),
        );
    }
    let peer = edited.mods["peer"].loads;
    let shell = edited.shell.loads;
    full.reload();
    let (result, installed) = edited.apply_module_reload_scoped(job);
    assert_eq!(result, ShellReload::Applied);
    assert_eq!(installed, OWNERS);
    assert_eq!(edited.mods["peer"].loads, peer);
    assert_eq!(edited.shell.loads, shell);
    assert!(full.mods["peer"].loads > peer && full.shell.loads > shell);
    let effects = compare(&mut full, &mut edited);
    assert_eq!(effects.len(), OWNERS.len());
    for (owner, selected) in [("inbox#left", "a"), ("inbox#right", "b")] {
        let state = edited.slot(owner).unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("selected"), Some(&Data::from(selected)));
    }
    for ((owner, topic), draft) in OWNERS
        .into_iter()
        .zip(["base", "left", "right"])
        .zip(["", "newer", "right"])
    {
        assert!(effects.contains(&(
            "audit".into(),
            owner.into(),
            Data::from(format!("{topic}/second"))
        )));
        assert!(text(&edited, owner).contains(&format!("second/{topic}/{draft}")));
    }
    let path = dir.path().join(FILE);
    let duplicate = edited.shell_loader().prepare_edit(&path).unwrap();
    let views = edited.views_run();
    assert_eq!(
        edited.apply_module_reload(duplicate),
        ShellReload::Unchanged
    );
    assert_eq!(views, edited.views_run());
    assert!(edited.take_outbox().is_empty());
}

#[test]
fn failed_edits_retain_last_good_and_recover_per_owner() {
    let dir = project(false);
    let mut full = open(dir.path());
    let mut edited = open(dir.path());
    let path = dir.path().join(FILE);
    let broken = SOURCE.replace("first", "second").replace(
        "return ui.column",
        r#"if topic == "left" then error("bad view") end
        return ui.column"#,
    );
    let mut draft = "left";
    for (source, failed) in [("return !!!", 3), (SOURCE, 0), (&broken, 1), (SOURCE, 0)] {
        fs::write(&path, source).unwrap();
        let job = edited.shell_loader().prepare_edit(&path).unwrap();
        full.reload();
        assert_eq!(edited.apply_module_reload(job), ShellReload::Applied);
        let effects = compare(&mut full, &mut edited);
        assert_eq!(edited.problems().len(), failed);
        assert_eq!(effects.len(), OWNERS.len() - failed);
        assert!(text(&edited, "inbox#left").contains(&format!("first/left/{draft}")));
        if failed == 1 {
            assert!(text(&edited, "inbox#right").contains("second/right/right"));
            assert!(effects.iter().all(|(_, owner, _)| owner != "inbox#left"));
            draft = "typed after rollback";
            for ws in [&mut full, &mut edited] {
                ws.send(
                    "inbox#left",
                    "inbox#left",
                    Data::map([("draft", Data::from(draft))]),
                );
            }
        }
    }
}

#[test]
fn unrelated_init_effects_are_deliberately_skipped() {
    let dir = project(false);
    fs::write(
        dir.path().join("mods/peer/main.luau"),
        r#"return mod {
        init = function() return {}, { { to = "provider:peer", msg = "started" } } end,
        view = function() return ui.text("peer") end
    }"#,
    )
    .unwrap();
    let mut ws = Workspace::open_for_window(
        dir.path(),
        false,
        None,
        [("messaging".to_owned(), true)].into(),
    );
    let peer = ("peer".to_owned(), "peer".to_owned(), Data::from("started"));
    assert!(ws.take_outbox().contains(&peer));
    let path = dir.path().join(FILE);
    fs::write(&path, SOURCE.replace("first", "second")).unwrap();
    let job = ws.shell_loader().prepare_edit(&path).unwrap();
    assert_eq!(ws.apply_module_reload(job), ShellReload::Applied);
    let effects = ws.take_outbox();
    assert_eq!(effects.len(), OWNERS.len());
    assert!(!effects.contains(&peer));
    ws.reload();
    let mut all = ws.take_outbox();
    assert!(all.contains(&peer));
    all.retain(|effect| effect != &peer);
    assert_eq!(all, effects);
}

#[test]
fn rejects_changes_to_dependencies_or_resolution() {
    let dir = project(false);
    let root = dir.path();
    let mut ws = open(root);
    let path = root.join(FILE);
    let loader = ws.shell_loader();
    for other in [
        "style.luau",
        "components/avatar.luau",
        "main.toml",
        "mods/inbox/other.luau",
    ] {
        let earlier = loader.prepare_edit(&path).unwrap();
        assert!(loader.prepare_edit(&root.join(other)).is_none());
        assert_eq!(ws.apply_module_reload(earlier), ShellReload::Superseded);
    }
    let new = root.join("mods/new/main.luau");
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::write(&new, SOURCE).unwrap();
    let job = ws.shell_loader().prepare_edit(&new).unwrap();
    assert_eq!(ws.apply_module_reload(job), ShellReload::Full);
    assert!(!ws.mods.contains_key("new"));
    ws.reload();
    assert!(ws.mods.contains_key("new"));
    fs::write(&path, [0xff]).unwrap();
    assert!(ws.shell_loader().prepare_edit(&path).is_none());
    fs::write(&path, vec![b'x'; crate::MAX_SOURCE + 1]).unwrap();
    assert!(ws.shell_loader().prepare_edit(&path).is_none());
    fs::remove_file(&path).unwrap();
    assert!(ws.shell_loader().prepare_edit(&path).is_none());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&new, &path).unwrap();
        assert!(ws.shell_loader().prepare_edit(&path).is_none());
    }
}

#[test]
fn rejects_old_work_across_batches_workspaces_and_root_changes() {
    let dir = project(false);
    let path = dir.path().join(FILE);
    let mut ws = open(dir.path());
    let mut other = open(dir.path());
    fs::write(&path, SOURCE.replace("first", "stale")).unwrap();
    let ticket = || ws.shell_loader().prepare_edit(&path).unwrap();
    assert_eq!(other.apply_module_reload(ticket()), ShellReload::Full);
    let earlier = ticket();
    fs::write(&path, SOURCE.replace("first", "current")).unwrap();
    let later = ticket();
    assert_eq!(ws.apply_module_reload(earlier), ShellReload::Superseded);
    assert!(text(&ws, "inbox#left").contains("first/left/left"));
    assert_eq!(ws.apply_module_reload(later), ShellReload::Applied);
    let manual = ws.shell_loader().prepare_edit(&path).unwrap();
    ws.reload();
    assert_eq!(ws.apply_module_reload(manual), ShellReload::Superseded);
    let stale = ws.shell_loader().prepare_edit(&path).unwrap();
    let overlay = tempfile::tempdir().unwrap();
    fs::create_dir_all(overlay.path().join("mods/inbox")).unwrap();
    let upper = overlay.path().join(FILE);
    fs::write(&upper, SOURCE.replace("first", "overlay")).unwrap();
    ws.set_roots(Roots::new([
        dir.path().to_owned(),
        overlay.path().to_owned(),
    ]));
    assert_eq!(ws.apply_module_reload(stale), ShellReload::Full);
    assert!(ws.shell_loader().prepare_edit(&upper).is_none());
    assert!(ws.shell_loader().prepare_edit(&path).is_none());
    assert!(text(&ws, "inbox#left").contains("overlay/left/left"));
}

#[test]
#[ignore = "paired release timings, run alone with --nocapture"]
fn measure_inbox() {
    let dir = project(true);
    let path = dir.path().join(FILE);
    let mut full = open(dir.path());
    let mut edited = open(dir.path());
    let count = edited.components().len();
    println!(
        "\nmodule_reload,pair,phase,first,revision,components,full_ns,prepare_ns,apply_ns,full_views,module_views,effects"
    );
    for pair in 0..20 {
        let revision = if pair % 2 == 0 {
            "other"
        } else {
            "first"
        };
        fs::write(&path, SOURCE.replace("first", revision)).unwrap();
        let full_first = matches!(pair % 4, 0 | 3);
        let before_full = full.views_run();
        let before_edit = edited.views_run();
        let reload = |ws: &mut Workspace| {
            let start = Instant::now();
            ws.reload();
            start.elapsed().as_nanos()
        };
        let mut full_ns = None;
        if full_first {
            full_ns = Some(reload(&mut full));
        }
        let start = Instant::now();
        let job = edited.shell_loader().prepare_edit(&path).unwrap();
        let prepared = Instant::now();
        let result = edited.apply_module_reload(job);
        let apply_ns = prepared.elapsed().as_nanos();
        let prepare_ns = prepared.duration_since(start).as_nanos();
        let full_ns = full_ns.unwrap_or_else(|| reload(&mut full));
        let full_views = full.views_run() - before_full;
        let module_views = edited.views_run() - before_edit;
        assert_eq!(result, ShellReload::Applied);
        assert!(edited.problems().is_empty(), "{:?}", edited.problems());
        assert!(full.problems().is_empty(), "{:?}", full.problems());
        assert!(text(&edited, "inbox#left").contains(&format!("{revision}/left/left")));
        let effects = compare(&mut full, &mut edited).len();
        assert_eq!(effects, OWNERS.len());
        let phase = if pair < 4 {
            "warmup"
        } else {
            "sample"
        };
        let first = if full_first {
            "full"
        } else {
            "module"
        };
        println!(
            "module_reload,{pair},{phase},{first},{revision},{count},{full_ns},{prepare_ns},{apply_ns},{full_views},{module_views},{effects}"
        );
    }
}

#[test]
fn shell_and_module_tickets_cannot_cross_or_overtake_each_other() {
    let dir = project(false);
    let mut ws = open(dir.path());
    let path = dir.path().join(FILE);
    let shell = dir.path().join("main.luau");
    let loader = ws.shell_loader();
    assert_eq!(ws.module_owners("inbox"), OWNERS);
    assert_eq!(ws.module_owners("peer"), ["peer"]);
    assert!(ws.module_owners("inbox#left").is_empty());
    assert!(loader.prepare(&path).is_none());
    let module = loader.prepare_edit(&path).unwrap();
    assert_eq!(module.module_name(), Some("inbox"));
    assert_eq!(ws.apply_shell_reload(module), ShellReload::Full);
    let main = loader.prepare_edit(&shell).unwrap();
    assert_eq!(main.module_name(), None);
    assert_eq!(ws.apply_module_reload(main), ShellReload::Full);

    let first = loader.prepare(&shell).unwrap();
    let second = loader.clone().prepare_edit(&path).unwrap();
    assert_eq!(ws.apply_shell_reload(first), ShellReload::Superseded);
    let third = loader.prepare_edit(&shell).unwrap();
    assert_eq!(ws.apply_module_reload(second), ShellReload::Superseded);
    assert_eq!(ws.apply_shell_reload(third), ShellReload::Unchanged);

    fs::write(&path, SOURCE.replace("first", "second")).unwrap();
    let first = loader.prepare_edit(&path).unwrap();
    let duplicate = loader
        .clone()
        .prepare_edit(&path.canonicalize().unwrap())
        .unwrap();
    assert_eq!(ws.apply_module_reload(first), ShellReload::Applied);
    assert_eq!(ws.take_outbox().len(), OWNERS.len());
    assert_eq!(ws.apply_module_reload(duplicate), ShellReload::Unchanged);
    assert!(ws.take_outbox().is_empty());
    assert_eq!(
        ws.slot("inbox#left").unwrap().source(),
        Some(path.as_path())
    );
}

#[test]
fn a_single_unsafe_peer_blocks_the_entire_edit_before_effects() {
    let dir = project(false);
    let mut ws = open(dir.path());
    let loader = ws.shell_loader();
    let path = dir.path().join(FILE);
    let before = OWNERS.map(|owner| ws.slot(owner).unwrap().loads);
    let views = ws.views_run();
    for source in [
        SOURCE.replace(
            "return ui.column",
            r#"if topic == "right" then return ui.mount { "peer", id = "new" } end
            return ui.column"#,
        ),
        SOURCE.replace("provider:audit", "peer"),
        SOURCE.replace("return mod {", r#"return mod { title = "Changed","#),
        SOURCE.replace(
            "return mod {",
            r#"return mod { subscribe = { "provider/left" },"#,
        ),
    ] {
        fs::write(&path, source).unwrap();
        let job = loader.prepare_edit(&path).unwrap();
        assert_eq!(ws.apply_module_reload(job), ShellReload::Full);
        assert_eq!(OWNERS.map(|owner| ws.slot(owner).unwrap().loads), before);
        assert_eq!(ws.views_run(), views);
        assert!(ws.slot("peer#new").is_none());
        assert!(ws.take_outbox().is_empty());
        assert!(ws.problems().is_empty());
    }
}

#[test]
fn retry_after_one_bad_view_does_not_repeat_healthy_peer_effects() {
    let dir = project(false);
    let mut ws = open(dir.path());
    let loader = ws.shell_loader();
    let path = dir.path().join(FILE);
    let broken = SOURCE.replace(
        "return ui.column",
        r#"if topic == "left" then error("broken") end
        return ui.column"#,
    );
    fs::write(&path, broken).unwrap();
    let first = loader.prepare_edit(&path).unwrap();
    let duplicate = loader.prepare_edit(&path).unwrap();
    let (result, installed) = ws.apply_module_reload_scoped(first);
    assert_eq!(result, ShellReload::Applied);
    assert_eq!(installed, ["inbox", "inbox#right"]);
    assert_eq!(ws.take_outbox().len(), 2);
    let peer = ws.slot("inbox#right").unwrap().loads;
    assert_eq!(
        ws.apply_module_reload_scoped(duplicate),
        (ShellReload::Applied, vec![])
    );
    assert!(ws.take_outbox().is_empty());
    assert_eq!(ws.slot("inbox#right").unwrap().loads, peer);
    assert!(ws.slot("inbox#left").unwrap().error().is_some());
}

#[test]
fn a_sleeping_mount_cannot_run_init_or_consume_resources() {
    let dir = project(false);
    let path = dir.path().join(FILE);
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
        init = function() return { visible = true } end,
        update = function(s) s.visible = false end,
        view = function(s) return ui.hsplit {
            ui.pane { ui.text "main" },
            ui.pane { lazy = true, visible = s.visible, ui.mount { "inbox", id = "lazy" } },
        } end,
    }"#,
    )
    .unwrap();
    let mut ws = Workspace::open_for_window(
        dir.path(),
        false,
        None,
        [("messaging".to_owned(), true)].into(),
    );
    ws.send(crate::SHELL, crate::SHELL, Data::Nil);
    assert!(ws.slot("inbox#lazy").is_some());
    assert_eq!(ws.take_outbox().len(), 2);
    fs::write(&path, SOURCE.replace("first", "second")).unwrap();
    let job = ws.shell_loader().prepare_edit(&path).unwrap();
    assert_eq!(
        ws.apply_module_reload_scoped(job),
        (ShellReload::Full, vec![])
    );
    assert!(ws.take_outbox().is_empty());
    assert!(text(&ws, "inbox").contains("first/base/"));
}

#[test]
fn files_starter_keeps_its_tree_and_provider_scope() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let starter = fs::read_to_string(repo.join("scripts/explorer/authoring/starter.luau")).unwrap();
    let path = root.join("mods/explorer/main.luau");
    fs::create_dir_all(root.join("mods/explorer")).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::copy(
        repo.join("app/components/file-icon.luau"),
        root.join("components/file-icon.luau"),
    )
    .unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod {
        view = function() return ui.row {
            ui.mount { "explorer", id = "files", props = { framed = true, id = "files" } },
            ui.mount "explorer",
        } end,
    }"#,
    )
    .unwrap();
    fs::write(&path, &starter).unwrap();
    let mut ws = Workspace::open(root, false);
    let files = "explorer#files";
    let effects = ws.take_outbox();
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].0, "files");
    assert_eq!(effects[0].1, files);
    ws.send(
        files,
        files,
        Data::map([("pane", Data::Bool(true)), ("width", Data::Integer(239))]),
    );
    let state = ws.slot(files).unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("paneWidth"), Some(&Data::Integer(239)));
    let candidate = starter.replace(">= 0 and entry.size", ">= 240 and entry.size");
    assert_ne!(starter, candidate);
    fs::write(&path, candidate).unwrap();
    let job = ws.shell_loader().prepare_edit(&path).unwrap();
    let (result, owners) = ws.apply_module_reload_scoped(job);
    assert_eq!(result, ShellReload::Applied);
    assert_eq!(owners, ["explorer", files]);
    assert_eq!(ws.take_outbox(), effects);
    assert_eq!(ws.slot(files).unwrap().state().unwrap().unwrap(), state);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

#[test]
fn traced_and_detached_owners_require_full_reload() {
    let dir = project(false);
    let mut ws = open(dir.path());
    let path = dir.path().join(FILE);
    let loader = ws.shell_loader();
    fs::write(&path, SOURCE.replace("first", "second")).unwrap();
    assert!(ws.trace_view("inbox#right", true));
    ws.send(
        "inbox#right",
        "inbox#right",
        Data::map([("draft", Data::from("traced"))]),
    );
    let samples = ws.slot("inbox#right").unwrap().view_history().count();
    assert!(samples > 0);
    let ticket = loader.prepare_edit(&path).unwrap();
    assert_eq!(
        ws.apply_module_reload_scoped(ticket),
        (ShellReload::Full, vec![])
    );
    assert_eq!(
        ws.slot("inbox#right").unwrap().view_history().count(),
        samples
    );
    assert!(ws.trace_view("inbox#right", false));
    ws.set_mod_window("inbox", Some(ws.window));
    let ticket = loader.prepare_edit(&path).unwrap();
    assert_eq!(
        ws.apply_module_reload_scoped(ticket),
        (ShellReload::Full, vec![])
    );
    assert!(text(&ws, "inbox#right").contains("first/right/traced"));
    assert!(ws.take_outbox().is_empty());
}

#[test]
fn special_mod_names_and_unrelated_identical_paths_stay_out() {
    let dir = project(false);
    let other = project(false);
    let ws = open(dir.path());
    let loader = ws.shell_loader();
    assert!(loader.prepare_edit(&other.path().join(FILE)).is_none());
    for name in ["devtools", "devtools-activity", "shell", "bad.name"] {
        let folder = dir.path().join("mods").join(name);
        fs::create_dir(&folder).unwrap();
        let path = folder.join("main.luau");
        fs::write(&path, SOURCE).unwrap();
        assert!(loader.prepare_edit(&path).is_none(), "{name}");
    }
}
