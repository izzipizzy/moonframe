use {
    crate::{AppLayer, DEVTOOLS, Data, Roots, SHELL, ShellReload, TextOf, Workspace},
    std::{fs, path::Path, thread, time::Instant},
    tempfile::TempDir,
};

const SHELL_SOURCE: &str = r#"return mod {
    init = function(previous) return previous or {n = 0} end,
    update = function(s) s.n += 1 end,
    view = function(s) return ui.text("first " .. s.n) end,
}"#;

fn fixture() -> (TempDir, Workspace) {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fs::write(root.join("main.luau"), SHELL_SOURCE).unwrap();
    fs::create_dir_all(root.join("mods/notes")).unwrap();
    fs::write(root.join("mods/notes/main.luau"), SHELL_SOURCE).unwrap();
    let ws = Workspace::open(root, false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (project, ws)
}

fn drawn(ws: &Workspace) -> String {
    ws.drawn_text(&TextOf::Mod(SHELL.into())).unwrap()
}

#[test]
fn shell_reload_keeps_live_input_and_unrelated_module_instances() {
    let (dir, mut ws) = fixture();
    let file = dir.path().join("main.luau");
    let before = ws.slot("notes").unwrap().loads;
    let loader = ws.shell_loader();
    fs::write(&file, SHELL_SOURCE.replace("first", "second")).unwrap();
    let prepared = thread::spawn(move || loader.prepare(&file))
        .join()
        .unwrap()
        .unwrap();
    let original_style = ws.style_generation;
    ws.send(SHELL, SHELL, Data::from("increment"));
    assert_eq!(drawn(&ws), "first 1");
    assert_eq!(ws.apply_shell_reload(prepared), ShellReload::Applied);
    assert_eq!(drawn(&ws), "second 1");
    assert_eq!(ws.slot("notes").unwrap().loads, before);
    assert_eq!(ws.style_generation, original_style);
    ws.reload();
    assert_eq!(drawn(&ws), "second 1");
    assert!(ws.slot("notes").unwrap().loads > before);
}

#[test]
fn a_duplicate_notification_does_not_displace_an_edit_in_flight() {
    let (dir, mut ws) = fixture();
    let file = dir.path().join("main.luau");
    let loader = ws.shell_loader();
    fs::write(&file, SHELL_SOURCE.replace("first", "second")).unwrap();
    let ready = loader.prepare(&file).unwrap();
    let duplicate = loader.clone().prepare(&file).unwrap();
    assert_eq!(ws.apply_shell_reload(ready), ShellReload::Applied);
    let before = ws.slot(SHELL).unwrap().loads;
    assert_eq!(ws.apply_shell_reload(duplicate), ShellReload::Unchanged);
    assert_eq!(ws.slot(SHELL).unwrap().loads, before);
    assert_eq!(drawn(&ws), "second 0");
}

#[test]
fn old_or_foreign_shell_work_never_overwrites_a_later_revision() {
    let (dir, mut ws) = fixture();
    let root = dir.path();
    let file = root.join("main.luau");
    let loader = ws.shell_loader();
    let first = loader.prepare(&file).unwrap();
    fs::write(&file, SHELL_SOURCE.replace("first", "second")).unwrap();
    let second = loader.clone().prepare(&file).unwrap();
    assert_eq!(ws.apply_shell_reload(first), ShellReload::Superseded);
    assert_eq!(ws.apply_shell_reload(second), ShellReload::Applied);
    let before = ws.slot(SHELL).unwrap().loads;
    assert_eq!(
        ws.apply_shell_reload(loader.prepare(&file).unwrap()),
        ShellReload::Unchanged
    );
    assert_eq!(ws.slot(SHELL).unwrap().loads, before);
    let pending = loader.prepare(&file).unwrap();
    fs::write(&file, SHELL_SOURCE.replace("first", "third")).unwrap();
    ws.reload();
    assert_eq!(ws.apply_shell_reload(pending), ShellReload::Superseded);
    assert_eq!(drawn(&ws), "third 0");
    let mut other = Workspace::open(root, false);
    assert_eq!(
        other.apply_shell_reload(loader.prepare(&file).unwrap()),
        ShellReload::Full
    );
    let lower = tempfile::tempdir().unwrap();
    ws.set_roots(Roots::new([lower.path().into(), root.into()]));
    assert_eq!(
        ws.apply_shell_reload(loader.prepare(&file).unwrap()),
        ShellReload::Full
    );
    assert_eq!(
        ws.apply_shell_reload(ws.shell_loader().prepare(&file).unwrap()),
        ShellReload::Unchanged
    );
}

#[test]
fn non_shell_changes_overlays_and_removal_require_full_reload() {
    let (dir, mut ws) = fixture();
    let root = dir.path();
    let file = root.join("main.luau");
    let layer = tempfile::tempdir().unwrap();
    let overlay = layer.path().join("main.luau");
    ws.set_roots(Roots::new([root.into(), layer.path().into()]));
    let loader = ws.shell_loader();
    let pending = loader.prepare(&file).unwrap();
    assert!(loader.prepare(&root.join("mods/notes/main.luau")).is_none());
    assert_eq!(ws.apply_shell_reload(pending), ShellReload::Superseded);
    assert!(loader.prepare(&root.join("style.luau")).is_none());
    fs::write(&overlay, SHELL_SOURCE.replace("first", "override")).unwrap();
    assert!(loader.prepare(&file).is_none());
    assert_eq!(
        ws.apply_shell_reload(loader.prepare(&overlay).unwrap()),
        ShellReload::Full
    );
    ws.reload();
    assert_eq!(drawn(&ws), "override 0");
    fs::remove_file(&overlay).unwrap();
    assert!(loader.prepare(&overlay).is_none());
    ws.reload();
    assert_eq!(drawn(&ws), "first 0");
}

#[test]
fn a_broken_edit_keeps_last_good_shell_and_recovers() {
    let (dir, mut ws) = fixture();
    let loader = ws.shell_loader();
    let file = dir.path().join("main.luau");
    for broken in [
        "return mod {",
        "return mod {view=function() error('broken') end}",
    ] {
        fs::write(&file, broken).unwrap();
        assert_eq!(
            ws.apply_shell_reload(loader.prepare(&file).unwrap()),
            ShellReload::Applied
        );
        assert!(ws.shell.error().is_some());
        assert_eq!(drawn(&ws), "first 0");
    }
    fs::write(&file, SHELL_SOURCE.replace("first", "recovered")).unwrap();
    assert_eq!(
        ws.apply_shell_reload(loader.prepare(&file).unwrap()),
        ShellReload::Applied
    );
    assert!(ws.shell.error().is_none());
    assert_eq!(drawn(&ws), "recovered 0");
}

#[test]
#[ignore = "release stage timings for the shipped component catalogue"]
fn measure_shell_reload_stages() {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("main.luau");
    fs::write(&file, SHELL_SOURCE).unwrap();
    let roots = Roots::bundled(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        vec![],
        AppLayer {
            path: project.path().into(),
            keep: vec![DEVTOOLS.into()],
        },
    );
    let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let loader = ws.shell_loader();
    for pair in 0..18 {
        for incremental in [pair % 2 != 0, pair % 2 == 0] {
            let name = format!("sample{pair}_{incremental}");
            fs::write(&file, SHELL_SOURCE.replace("first", &name)).unwrap();
            let mut marks = Vec::with_capacity(8);
            let start = Instant::now();
            if incremental {
                let prepared = loader.prepare(&file).unwrap();
                marks.push(("prepare", Instant::now()));
                assert_eq!(ws.apply_shell_reload(prepared), ShellReload::Applied);
                marks.push(("apply", Instant::now()));
            } else {
                ws.reload_stages(|stage| marks.push((stage, Instant::now())));
            }
            let finished = Instant::now();
            assert_eq!(drawn(&ws), format!("{name} 0"));
            assert!(ws.problems().is_empty(), "{:?}", ws.problems());
            let mut last = start;
            print!(
                "reload,{pair},{incremental},{}",
                finished.duration_since(start).as_nanos()
            );
            for (stage, time) in marks {
                print!(",{stage}={}", time.duration_since(last).as_nanos());
                last = time;
            }
            println!();
        }
    }
}
