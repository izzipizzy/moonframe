use crate::{CaptureError, CaptureGrant, ComponentCapture, ListWindow, Workspace};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: "shell",
    inputs: &[],
};

const SOURCE: &str = r#"return mod {
    init = function(previous) return previous or { query = "abc" } end,
    view = function(s, app)
        return ui.column { gap = "small",
            ui.text { text = "Title", tone = "muted", weight = "normal" },
            ui.input { id = "search", value = s.query, focus = true, change = "typed" },
            ui.list { id = "rows", count = 100, row_height = 24,
                row = function(i)
                    return ui.row { msg = { open = i }, semantic = { action = "item.open", id = tostring(i) },
                        ui.text { text = "Row " .. i }, ui.text "Details" }
                end },
        }
    end,
}"#;

fn setup() -> (Workspace, ComponentCapture) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.luau"), SOURCE).unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.set_list_window("shell", "rows", ListWindow { start: 50, len: 2 }));
    let revision = ws.component_revision("shell", GRANT).unwrap();
    let cap = ws.capture_component("shell", &revision, GRANT).unwrap();
    (ws, cap)
}

#[test]
fn layout_and_style_are_opt_in_even_when_text_changes() {
    let (mut ws, cap) = setup();
    let title = SOURCE.replace("Title", "Heading");
    let plain = cap.preview_edit(&ws, GRANT, SOURCE, &title).unwrap();
    assert_eq!(plain.changed_texts(), 1);
    assert_eq!(plain.changed_layout(), 0);
    assert_eq!(plain.changed_styles(), 0);
    for (from, to, layout, styles) in [
        ("small", "large", 1, 0),
        ("muted", "accent", 0, 1),
        ("normal", "bold", 0, 1),
    ] {
        let candidate = SOURCE.replace(from, to);
        let preview = cap
            .preview_presentation(&ws, GRANT, SOURCE, &candidate)
            .unwrap();
        let replay = || cap.prepare_edit_replay(&ws, GRANT).unwrap().run().unwrap();
        assert_eq!(
            replay()
                .preview_edit(&cap, &ws, GRANT, SOURCE, &candidate)
                .err(),
            Some(CaptureError::Unsupported)
        );
        let split = replay()
            .preview_presentation(&cap, &ws, GRANT, SOURCE, &candidate)
            .unwrap();
        assert_eq!(split.view(), preview.view());
        assert_eq!(preview.changed_texts(), 0);
        assert_eq!(preview.changed_layout(), layout);
        assert_eq!(preview.changed_styles(), styles);
        assert_eq!(
            cap.preview_edit(&ws, GRANT, SOURCE, &title.replace(from, to))
                .err(),
            Some(CaptureError::Unsupported)
        );
    }

    let after = SOURCE
        .replace("small", "large")
        .replace("muted", "accent")
        .replace("normal", "bold");
    let mut preview = cap
        .preview_presentation(&ws, GRANT, SOURCE, &after)
        .unwrap();
    assert_eq!(preview.changed_texts(), 0);
    assert_eq!(preview.changed_layout(), 1);
    assert_eq!(preview.changed_styles(), 1);
    assert!(cap.matches_live(&ws, GRANT).unwrap());
    let staged = preview.view().unwrap().clone();
    let mut undo = preview.apply(&mut ws, GRANT).unwrap();
    let live = ws
        .capture_component("shell", undo.revision(), GRANT)
        .unwrap();
    assert_eq!(*live.expected, staged);
    assert_ne!(live.expected, cap.expected);
    assert!(live.replay().unwrap().matches);
    undo.undo(&mut ws, GRANT).unwrap();
    assert!(cap.matches_live(&ws, GRANT).unwrap());
}

#[test]
fn only_built_rows_count_and_recovery_checks_the_new_window() {
    let (mut ws, cap) = setup();
    let after = SOURCE
        .replace("msg =", "gap = 'none', msg =")
        .replace("text = \"Row ", "tone = 'warning', text = \"Item ");
    let mut preview = cap
        .preview_presentation(&ws, GRANT, SOURCE, &after)
        .unwrap();
    assert_eq!(preview.changed_texts(), 2);
    assert_eq!(preview.changed_layout(), 2);
    assert_eq!(preview.changed_styles(), 2);
    let mut undo = preview.apply(&mut ws, GRANT).unwrap();
    assert!(ws.set_list_window("shell", "rows", ListWindow { start: 80, len: 1 }));
    assert_eq!(undo.undo(&mut ws, GRANT), Err(CaptureError::Stale));
    let recovery = undo.preview_recovery(&ws, GRANT).unwrap();
    assert_eq!(recovery.changed_texts(), 1);
    assert_eq!(recovery.changed_layout(), 1);
    assert_eq!(recovery.changed_styles(), 1);
}

#[test]
fn allowed_differences_cannot_mask_other_changes() {
    let (mut ws, cap) = setup();
    let edited = SOURCE.replace("small", "large").replace("muted", "accent");
    for (from, to) in [
        ("ui.column", "ui.row"),
        ("ui.input", "ui.text 'Extra', ui.input"),
        ("ui.text { text", "\nui.text { text"),
        ("gap =", "padding = 'large', gap ="),
        ("tone =", "class = 'title', tone ="),
        ("tone =", "size = 'large', tone ="),
        ("open = i", "open = 1"),
        ("item.open", "item.close"),
        ("search", "filter"),
        ("s.query", "'changed'"),
        ("typed", "submitted"),
        ("focus = true", "focus = false"),
        ("row_height = 24", "row_height = 25"),
        ("count = 100", "count = 99"),
        (
            "return ui.column",
            "local unused = app.extra; return ui.column",
        ),
        ("return previous", "previous.query = 'x'; return previous"),
        ("} end,", "}, {{to = 'provider:test', msg = 'sent'}} end,"),
    ] {
        let source = edited.replace(from, to);
        assert_eq!(
            cap.preview_presentation(&ws, GRANT, SOURCE, &source).err(),
            Some(CaptureError::Unsupported),
            "{from} -> {to}"
        );
        assert!(cap.matches_live(&ws, GRANT).unwrap());
        assert!(ws.take_outbox().is_empty());
        assert!(ws.take_requests().is_empty());
    }
    assert_eq!(
        cap.preview_presentation(&ws, GRANT, SOURCE, &format!("{SOURCE} -- same draw"))
            .err(),
        Some(CaptureError::Unsupported)
    );
}
