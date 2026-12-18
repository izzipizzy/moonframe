use {
    crate::{CaptureError, CaptureGrant, ComponentCapture, Data, ListWindow, TextOf, Workspace},
    std::fs,
    tempfile::TempDir,
};

const OWNER: &str = "rows#one";
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &["left"],
};
const DENIED: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &[],
};
const SOURCE: &str = r#"local calls = 0
return mod {
    init = function(previous) return previous or { n = 0 } end,
    update = function(s) calls += 1; s.n = calls end,
    view = function(s, app, props)
        local title = props and props.title or ""
        return ui.column {
            ui.input { id = "search", value = title, change = { typed = true } },
            ui.list { id = "rows", count = 200, row_height = 20,
                row = function(i)
                    return ui.row { msg = { select = i }, semantic = { action = "inbox.open", id = tostring(i) },
                        ui.text("Old" .. title .. i .. "/" .. s.n .. tostring(app.left)) }
                end },
        }
    end,
}"#;

fn setup() -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("mods/rows")).unwrap();
    fs::write(dir.path().join("mods/rows/main.luau"), SOURCE).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
        init = function() return { shown = true } end,
        update = function(s) s.shown = not s.shown end,
        view = function(s)
            if not s.shown then return ui.text "hidden" end
            return ui.mount { "rows", id = "one", props = { title = "Row" } }
        end,
    }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("left", Data::from("!"));
    ws.send(OWNER, OWNER, Data::Nil);
    assert!(ws.set_list_window(OWNER, "rows", ListWindow { start: 72, len: 2 }));
    (dir, ws)
}

fn capture(ws: &Workspace) -> ComponentCapture {
    let revision = ws.component_revision(OWNER, GRANT).unwrap();
    ws.capture_component(OWNER, &revision, GRANT).unwrap()
}

fn text(ws: &Workspace) -> String {
    ws.drawn_text(&TextOf::Mod(OWNER.into())).unwrap()
}

fn candidate() -> String {
    SOURCE.replace("Old", "New")
}

#[test]
fn private_swap_and_undo_preserve_original_closures_props_and_scrolled_rows() {
    let (dir, mut ws) = setup();
    let cap = capture(&ws);
    dir.close().unwrap();
    let draws = ws.views_run();
    let mut preview = cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).unwrap();
    let staged = preview.view().unwrap().clone();
    assert_eq!(preview.changed_texts(), 2);
    assert_ne!(staged, *cap.expected);
    assert!(text(&ws).contains("OldRow73/1!"));
    assert_eq!(
        preview.apply(&mut ws, DENIED).err(),
        Some(CaptureError::Denied)
    );
    let mut undo = preview.apply(&mut ws, GRANT).unwrap();
    assert!(preview.view().is_none());
    assert_eq!(ws.slot(OWNER).unwrap().view(), Some(&staged));
    assert_eq!(
        preview.apply(&mut ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
    let applied = capture(&ws);
    assert_eq!(applied.revision(), undo.revision());
    assert_ne!(applied.revision(), cap.revision());
    assert_eq!(applied.source.as_deref(), Some(candidate().as_str()));
    assert_eq!(applied.state, cap.state);
    assert_eq!(applied.props, cap.props);
    assert!(applied.replay().unwrap().matches);
    assert!(text(&ws).contains("NewRow73/1!"));
    assert_eq!(undo.undo(&mut ws, DENIED), Err(CaptureError::Denied));
    let restored = undo.undo(&mut ws, GRANT).unwrap();
    assert_ne!(restored, cap.revision());
    assert_ne!(restored, undo.revision());
    assert_eq!(restored, capture(&ws).revision());
    assert_eq!(undo.undo(&mut ws, GRANT), Err(CaptureError::Stale));
    assert!(cap.matches_live(&ws, GRANT).unwrap());
    assert_eq!(ws.views_run(), draws);
    ws.send(OWNER, OWNER, Data::Nil);
    assert!(text(&ws).contains("OldRow73/2!"));
}

#[test]
fn rejects_invalid_noop_effectful_and_non_text_changes_without_touching_live_mod() {
    let (_dir, mut ws) = setup();
    let cap = capture(&ws);
    let new = candidate();
    assert_eq!(
        cap.preview_edit(&ws, GRANT, "other", &new).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(
        cap.preview_edit(&ws, DENIED, SOURCE, &new).err(),
        Some(CaptureError::Denied)
    );
    let wrong = CaptureGrant {
        owner: "rows",
        ..GRANT
    };
    assert_eq!(
        cap.preview_edit(&ws, wrong, SOURCE, &new).err(),
        Some(CaptureError::Denied)
    );
    for source in [
        SOURCE.into(),
        format!("{SOURCE} -- no visible edit"),
        "broken(".into(),
        new.replace(
            "return previous",
            "error('failed migration'); return previous",
        ),
        new.replace("return previous", "previous.n += 1; return previous"),
        new.replace(
            "{ n = 0 } end",
            "{ n = 0 }, {{to='provider:test',msg='sent'}} end",
        ),
        new.replace("local title", "props.title = 'other'; local title"),
        new.replace("local title", "s.n = 42; local title"),
        new.replace("local title", "local unused = app.secret; local title"),
        new.replace("select = i", "select = 1"),
        new.replace("inbox.open", "inbox.delete"),
        new.replace("typed = true", "typed = false"),
        new.replace("row_height = 20", "row_height = 21"),
        new.replace("init =", "subscribe = {'secret'}, init ="),
        new.replace("ui.text(", "ui.bad("),
    ] {
        let error = cap.preview_edit(&ws, GRANT, SOURCE, &source).err();
        assert!(error.is_some(), "{source}");
        let replay = cap.prepare_edit_replay(&ws, GRANT).unwrap().run().unwrap();
        assert_eq!(
            replay.preview_edit(&cap, &ws, GRANT, SOURCE, &source).err(),
            error
        );
        assert_eq!(capture(&ws).revision(), cap.revision());
        assert!(cap.matches_live(&ws, GRANT).unwrap());
        assert!(ws.take_outbox().is_empty());
        assert!(ws.take_requests().is_empty());
    }
}

#[test]
fn intervening_draw_reload_or_remount_invalidates_both_directions() {
    for change in [0, 1, 2] {
        for apply in [false, true] {
            let (_dir, mut ws) = setup();
            let cap = capture(&ws);
            let mut preview = cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).unwrap();
            let undo = apply.then(|| preview.apply(&mut ws, GRANT).unwrap());
            match change {
                0 => {
                    ws.set_host("left", Data::from("?"));
                },
                1 => ws.reload(),
                _ => {
                    ws.send("shell", "shell", Data::Nil);
                    ws.send("shell", "shell", Data::Nil);
                },
            }
            let current = capture(&ws);
            if let Some(mut undo) = undo {
                assert_eq!(undo.undo(&mut ws, GRANT), Err(CaptureError::Stale));
            } else {
                assert_eq!(
                    preview.apply(&mut ws, GRANT).err(),
                    Some(CaptureError::Stale)
                );
            }
            assert_eq!(current.revision(), capture(&ws).revision());
            assert!(current.matches_live(&ws, GRANT).unwrap());
        }
    }
}

#[test]
fn staged_row_closures_and_view_stay_live_after_apply() {
    let (dir, mut ws) = setup();
    let cap = capture(&ws);
    let mut preview = cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).unwrap();
    let mut competing = cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).unwrap();
    let mut undo = preview.apply(&mut ws, GRANT).unwrap();
    assert_eq!(
        competing.apply(&mut ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
    assert!(ws.set_list_window(OWNER, "rows", ListWindow { start: 100, len: 2 }));
    assert!(text(&ws).contains("NewRow101/1!"));
    assert_eq!(undo.undo(&mut ws, GRANT), Err(CaptureError::Stale));
    ws.set_host("left", Data::from("?"));
    assert!(text(&ws).contains("NewRow101/1?"));
    assert_eq!(
        fs::read_to_string(dir.path().join("mods/rows/main.luau")).unwrap(),
        SOURCE
    );
    ws.reload();
    assert!(text(&ws).contains("OldRow101/1?"));
}

#[test]
fn original_must_replay_before_a_candidate_can_replace_it() {
    let (dir, mut ws) = setup();
    let source = SOURCE.replace(".. s.n ..", ".. calls ..");
    fs::write(dir.path().join("mods/rows/main.luau"), &source).unwrap();
    ws.reload();
    ws.send(OWNER, OWNER, Data::Nil);
    let cap = capture(&ws);
    assert!(!cap.replay().unwrap().matches);
    assert_eq!(
        cap.preview_edit(&ws, GRANT, &source, &candidate()).err(),
        Some(CaptureError::Replay)
    );
    assert!(cap.matches_live(&ws, GRANT).unwrap());
}

#[test]
fn worker_uses_frozen_components_translations_and_formatter_after_files_disappear() {
    let (dir, mut ws) = setup();
    let source = format!(
        "local label = use \"label\"\n{}",
        SOURCE.replace("ui.text(", "label(")
    );
    fs::create_dir_all(dir.path().join("components")).unwrap();
    fs::create_dir_all(dir.path().join("locales/en-US")).unwrap();
    fs::create_dir_all(dir.path().join("locales/fr")).unwrap();
    fs::write(dir.path().join("mods/rows/main.luau"), &source).unwrap();
    fs::write(
        dir.path().join("components/label.luau"),
        r#"return component {
        build = function(value)
            return ui.text(value .. ui.t("hello") .. ui.t("fallback") .. ui.number(12.5))
        end,
    }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("locales/en-US/main.ftl"),
        "hello = Hello\nfallback = !\n",
    )
    .unwrap();
    fs::write(dir.path().join("locales/fr/main.ftl"), "hello = Bonjour\n").unwrap();
    ws.set_languages(&["fr"]);
    ws.reload();
    assert!(text(&ws).contains("Bonjour!12,5"), "{}", text(&ws));
    let cap = capture(&ws);
    dir.close().unwrap();
    let job = cap.prepare_edit_replay(&ws, GRANT).unwrap();
    let replay = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    let after = source.replace("Old", "New");
    let mut preview = replay
        .preview_edit(&cap, &ws, GRANT, &source, &after)
        .unwrap();
    assert_eq!(
        preview.view(),
        cap.preview_edit(&ws, GRANT, &source, &after)
            .unwrap()
            .view()
    );
    let mut undo = preview.apply(&mut ws, GRANT).unwrap();
    assert!(text(&ws).contains("NewRow"));
    undo.undo(&mut ws, GRANT).unwrap();
    assert!(cap.matches_live(&ws, GRANT).unwrap());
}

#[test]
fn stalled_worker_never_owns_either_workspace_or_authorizes_a_later_draw() {
    use std::{sync::mpsc, thread};
    let (_other, mut other) = setup();
    for change in 0..4 {
        let (_dir, mut ws) = setup();
        let cap = capture(&ws);
        let job = cap.prepare_edit_replay(&ws, GRANT).unwrap();
        let second = cap.prepare_edit_replay(&ws, GRANT).unwrap();
        let (release, wait) = mpsc::channel();
        let (send, done) = mpsc::channel();
        let worker = thread::spawn(move || {
            wait.recv().unwrap();
            send.send(job.run()).unwrap();
        });
        let previous = text(&other);
        other.send(OWNER, OWNER, Data::from("typing"));
        assert_ne!(text(&other), previous);
        assert!(matches!(done.try_recv(), Err(mpsc::TryRecvError::Empty)));
        match change {
            0 => {
                ws.set_host("left", Data::from("?"));
            },
            1 => ws.reload(),
            2 => {
                ws.send("shell", "shell", Data::Nil);
                ws.send("shell", "shell", Data::Nil);
            },
            _ => assert!(ws.set_list_window(OWNER, "rows", ListWindow { start: 88, len: 2 })),
        }
        let fresh = capture(&ws);
        release.send(()).unwrap();
        let replay = done.recv().unwrap().unwrap();
        worker.join().unwrap();
        let direct = cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).err();
        assert_eq!(direct, Some(CaptureError::Stale));
        assert_eq!(
            replay
                .preview_edit(&cap, &ws, GRANT, SOURCE, &candidate())
                .err(),
            direct
        );
        assert_ne!(fresh.revision(), cap.revision());
        assert_eq!(
            second
                .run()
                .unwrap()
                .preview_edit(&fresh, &ws, GRANT, SOURCE, &candidate())
                .err(),
            Some(CaptureError::Stale)
        );
        assert!(fresh.matches_live(&ws, GRANT).unwrap());
    }
}

#[test]
fn worker_checks_current_grant_before_and_after_and_rejects_non_replayable_upvalues() {
    let (dir, mut ws) = setup();
    let cap = capture(&ws);
    assert_eq!(
        cap.prepare_edit_replay(&ws, DENIED).err(),
        Some(CaptureError::Denied)
    );
    for grant in [DENIED, CaptureGrant {
        inputs: &["left", "right"],
        ..GRANT
    }] {
        let replay = cap.prepare_edit_replay(&ws, GRANT).unwrap().run().unwrap();
        assert_eq!(
            replay
                .preview_edit(&cap, &ws, grant, SOURCE, &candidate())
                .err(),
            Some(CaptureError::Denied)
        );
    }
    let source = SOURCE.replace(".. s.n ..", ".. calls ..");
    fs::write(dir.path().join("mods/rows/main.luau"), &source).unwrap();
    ws.reload();
    ws.send(OWNER, OWNER, Data::Nil);
    let cap = capture(&ws);
    let replay = cap.prepare_edit_replay(&ws, GRANT).unwrap().run().unwrap();
    assert_eq!(
        replay
            .preview_edit(&cap, &ws, GRANT, &source, &candidate())
            .err(),
        Some(CaptureError::Replay)
    );
}

#[test]
fn worker_cannot_substitute_a_new_capture_of_the_same_clamped_range() {
    let (_dir, mut ws) = setup();
    assert!(ws.set_list_window(OWNER, "rows", ListWindow { start: 198, len: 2 }));
    let cap = capture(&ws);
    let replay = cap.prepare_edit_replay(&ws, GRANT).unwrap().run().unwrap();
    assert!(!ws.set_list_window(OWNER, "rows", ListWindow { start: 198, len: 3 }));
    let fresh = capture(&ws);
    assert_eq!(fresh.revision(), cap.revision());
    assert_eq!(fresh.expected, cap.expected);
    assert_eq!(
        cap.preview_edit(&ws, GRANT, SOURCE, &candidate()).err(),
        Some(CaptureError::Stale)
    );
    assert!(fresh.preview_edit(&ws, GRANT, SOURCE, &candidate()).is_ok());
    assert_eq!(
        replay
            .preview_edit(&fresh, &ws, GRANT, SOURCE, &candidate())
            .err(),
        Some(CaptureError::Stale)
    );
}
