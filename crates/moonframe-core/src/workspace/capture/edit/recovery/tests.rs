use {
    crate::{
        CaptureError, CaptureGrant, ComponentCapture, Data, EditUndo, ListWindow, TextOf, Workspace,
    },
    std::fs,
    tempfile::TempDir,
};

const OWNER: &str = "rows#one";
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &["suffix"],
};
const FILE: &str = "mods/rows/main.luau";
const SOURCE: &str = r#"return mod {
    init = function(previous) return previous or { n = 0 } end,
    update = function(s) s.n += 1 end,
    view = function(s, app, props)
        local label = "Old"
        local title = props and props.title or ""
        return ui.column { gap = "small",
            ui.list { id = "rows", count = 200, row_height = 20,
                row = function(i)
                    return ui.text(label .. title .. i .. "/" .. s.n .. tostring(app.suffix))
                end },
        }
    end,
}"#;

fn setup(source: &str) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("mods/rows")).unwrap();
    fs::write(dir.path().join(FILE), source).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            init = function() return { title = "A" } end,
            update = function(s, msg) s.title = msg end,
            view = function(s)
                if s.title == "" then return ui.text "hidden" end
                return ui.mount { "rows", id = "one", props = { title = s.title } }
            end,
        }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("suffix", Data::from("!"));
    (dir, ws)
}

fn capture(ws: &Workspace) -> ComponentCapture {
    let revision = ws.component_revision(OWNER, GRANT).unwrap();
    ws.capture_component(OWNER, &revision, GRANT).unwrap()
}

fn install(ws: &mut Workspace, before: &str, after: &str) -> EditUndo {
    capture(ws)
        .preview_edit(ws, GRANT, before, after)
        .unwrap()
        .apply(ws, GRANT)
        .unwrap()
}

fn text(ws: &Workspace) -> String {
    ws.drawn_text(&TextOf::Mod(OWNER.into())).unwrap()
}

#[test]
fn recovery_keeps_new_state_props_inputs_and_rows_without_reading_disk() {
    let (dir, mut ws) = setup(SOURCE);
    let mut undo = install(&mut ws, SOURCE, &SOURCE.replace("Old", "New"));
    ws.send("shell", "shell", Data::from("B"));
    ws.send(OWNER, OWNER, Data::Nil);
    ws.set_host("suffix", Data::from("?"));
    assert!(ws.set_list_window(OWNER, "rows", ListWindow { start: 72, len: 2 }));
    dir.close().unwrap();

    let latest = capture(&ws);
    assert!(text(&ws).contains("NewB73/1?"));
    assert_eq!(undo.undo(&mut ws, GRANT), Err(CaptureError::Stale));
    let mut preview = undo.preview_recovery(&ws, GRANT).unwrap();
    assert_eq!(preview.changed_texts(), 2);
    assert_eq!(capture(&ws).revision(), latest.revision());
    assert!(latest.matches_live(&ws, GRANT).unwrap());

    let mut reverse = preview.apply(&mut ws, GRANT).unwrap();
    let recovered = capture(&ws);
    assert_eq!(recovered.source.as_deref(), Some(SOURCE));
    assert_eq!(recovered.state, latest.state);
    assert_eq!(recovered.props, latest.props);
    assert_eq!(recovered.lists, latest.lists);
    assert!(text(&ws).contains("OldB73/1?"));
    reverse.undo(&mut ws, GRANT).unwrap();
    assert!(latest.matches_live(&ws, GRANT).unwrap());
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
}

#[test]
fn a_racing_update_requires_a_fresh_preview() {
    let (_dir, mut ws) = setup(SOURCE);
    let undo = install(&mut ws, SOURCE, &SOURCE.replace("Old", "New"));
    ws.send(OWNER, OWNER, Data::Nil);
    let mut preview = undo.preview_recovery(&ws, GRANT).unwrap();
    ws.send(OWNER, OWNER, Data::Nil);
    assert_eq!(
        preview.apply(&mut ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
    assert!(text(&ws).contains("NewA1/2!"));
    undo.preview_recovery(&ws, GRANT)
        .unwrap()
        .apply(&mut ws, GRANT)
        .unwrap();
    ws.send(OWNER, OWNER, Data::Nil);
    assert!(text(&ws).contains("OldA1/3!"));
}

#[test]
fn recovery_is_unavailable_while_current_or_after_strict_undo() {
    let (_dir, mut ws) = setup(SOURCE);
    let mut undo = install(&mut ws, SOURCE, &SOURCE.replace("Old", "New"));
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
    undo.undo(&mut ws, GRANT).unwrap();
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Stale)
    );
}

#[test]
fn identical_reload_different_reload_and_remount_break_continuity() {
    let installed = SOURCE.replace("Old", "New");
    let other = SOURCE.replace("Old", "Other");
    for replacement in [Some(&installed), Some(&other), None] {
        let (dir, mut ws) = setup(SOURCE);
        let undo = install(&mut ws, SOURCE, &installed);
        if let Some(source) = replacement {
            fs::write(dir.path().join(FILE), source).unwrap();
            ws.reload();
        } else {
            let generation = ws.slot(OWNER).unwrap().loads;
            ws.send("shell", "shell", Data::from(""));
            assert!(ws.slot(OWNER).is_none());
            ws.send("shell", "shell", Data::from("A"));
            // Match both the bytes and the generation on the new mount.
            install(&mut ws, SOURCE, &installed);
            assert_eq!(ws.slot(OWNER).unwrap().loads, generation);
        }
        let current = capture(&ws);
        assert_eq!(
            current.source.as_deref(),
            Some(replacement.unwrap_or(&installed).as_str())
        );
        assert_eq!(
            undo.preview_recovery(&ws, GRANT).err(),
            Some(CaptureError::Stale)
        );
        assert_eq!(capture(&ws).revision(), current.revision());
    }
}

#[test]
fn new_live_reads_require_authorization_and_reverse_reads_must_match() {
    let conditional = SOURCE.replace(
        "local title",
        "if s.n > 0 then local unused = app.secret end; local title",
    );
    let extended = CaptureGrant {
        inputs: &["suffix", "secret"],
        ..GRANT
    };
    let (_dir, mut ws) = setup(SOURCE);
    let undo = install(&mut ws, SOURCE, &conditional.replace("Old", "New"));
    ws.send(OWNER, OWNER, Data::Nil);
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Denied)
    );
    assert_eq!(
        undo.preview_recovery(&ws, extended).err(),
        Some(CaptureError::Unsupported)
    );

    let (_dir, mut ws) = setup(&conditional);
    let undo = install(&mut ws, &conditional, &SOURCE.replace("Old", "New"));
    ws.send(OWNER, OWNER, Data::Nil);
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Unsupported)
    );
    assert!(text(&ws).contains("NewA1/1!"));
}

#[test]
fn original_initializer_cannot_migrate_or_send_on_new_state() {
    for effect in [
        "previous.n = 0",
        "return previous, {{to = 'provider:test', msg = 'init'}}",
    ] {
        let original = SOURCE.replace(
            "return previous",
            &format!("if previous and previous.n > 0 then {effect} end; return previous"),
        );
        let (_dir, mut ws) = setup(&original);
        let undo = install(&mut ws, &original, &SOURCE.replace("Old", "New"));
        ws.send(OWNER, OWNER, Data::Nil);
        let latest = capture(&ws);
        assert_eq!(
            undo.preview_recovery(&ws, GRANT).err(),
            Some(CaptureError::Unsupported)
        );
        assert_eq!(capture(&ws).state, latest.state);
        assert!(latest.matches_live(&ws, GRANT).unwrap());
        assert!(ws.take_outbox().is_empty());
        assert!(ws.take_requests().is_empty());
    }
}

#[test]
fn identical_draw_can_restore_code_for_later_interactions() {
    let original = SOURCE.replace("\"Old\"", "if s.n == 1 then \"Same\" else \"Old\"");
    let (_dir, mut ws) = setup(&original);
    let undo = install(&mut ws, &original, &original.replace("Old", "New"));
    ws.send(OWNER, OWNER, Data::Nil);
    assert!(text(&ws).contains("SameA1/1!"));
    let mut preview = undo.preview_recovery(&ws, GRANT).unwrap();
    assert_eq!(preview.changed_texts(), 0);
    preview.apply(&mut ws, GRANT).unwrap();
    ws.send(OWNER, OWNER, Data::Nil);
    assert!(text(&ws).contains("OldA1/2!"));
}

#[test]
fn recovery_honors_the_original_presentation_permission() {
    let (_dir, mut ws) = setup(SOURCE);
    let after = SOURCE.replace("small", "large");
    let undo = capture(&ws)
        .preview_presentation(&ws, GRANT, SOURCE, &after)
        .unwrap()
        .apply(&mut ws, GRANT)
        .unwrap();
    ws.send(OWNER, OWNER, Data::Nil);
    let mut preview = undo.preview_recovery(&ws, GRANT).unwrap();
    assert_eq!(preview.changed_layout(), 1);
    preview.apply(&mut ws, GRANT).unwrap();
    assert!(text(&ws).contains("OldA1/1!"));

    let conditional = SOURCE
        .replace("\"small\"", "if s.n > 0 then \"large\" else \"small\"")
        .replace("Old", "New");
    let (_dir, mut ws) = setup(SOURCE);
    let undo = install(&mut ws, SOURCE, &conditional);
    ws.send(OWNER, OWNER, Data::Nil);
    assert_eq!(
        undo.preview_recovery(&ws, GRANT).err(),
        Some(CaptureError::Unsupported)
    );
}
