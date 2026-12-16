use {
    crate::window_agent::proposal::prefix::{MARKER, PrefixEdit, rewrite, valid_prefix},
    moonframe_core::{
        CaptureError, CaptureGrant, CapturePicker, ComponentCapture, Data, Node, SHELL,
        SemanticAction, Workspace,
    },
    std::{cell::Cell, fs, rc::Rc},
};

const PREFIX: &str = "Unavailable: ";
const SOURCE: &str = r#"-- A host-approved display.
local DISABLED_REASON_PREFIX = ""
return component {
    example = { id = "sample" },
    init = function(previous) return previous or { reason = "Save first" } end,
    update = function(state, msg) state.reason = msg end,
    build = function(props, state)
        local action = ui.declare_action {
            action = "run", id = "b", effects = { "send" },
            available = function() return false, "unavailable" end,
        }
        local display = DISABLED_REASON_PREFIX .. state.reason
        return action.row({}, ui.row {
            ui.text(props.id),
            ui.text { display, reason_display = "disabled_reason_prefix" },
        })
    end,
}"#;

const A: CaptureGrant<'static> = CaptureGrant {
    owner: "shell/sample#left",
    inputs: &[],
};
const B: CaptureGrant<'static> = CaptureGrant {
    owner: "shell/sample#right",
    inputs: &[],
};
const GRANTS: &[CaptureGrant<'static>] = &[
    CaptureGrant {
        owner: SHELL,
        inputs: &[],
    },
    A,
    B,
];
const FILE: &str = "components/sample.luau";

fn project(source: &str) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("components")).unwrap();
    fs::write(dir.path().join(FILE), source).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"local sample = use "sample"
        return mod { view = function()
            return ui.column { sample { id = "left" }, sample { id = "right" } }
        end }"#,
    )
    .unwrap();
    let ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn pick(ws: &mut Workspace, grant: CaptureGrant<'_>) -> ComponentCapture {
    let result = Rc::new(Cell::new(None));
    let receiver = result.clone();
    ws.arm_capture(CapturePicker::new(grant, move |r| receiver.set(Some(r))).with_action());
    let revision = ws.capture_pick_revision(grant.owner).unwrap();
    let target = SemanticAction {
        action: "run".into(),
        id: "b".into(),
    };
    ws.finish_capture_pick_with_action(|_| Some((grant.owner.into(), Some((revision, target)))));
    result.take().unwrap().unwrap()
}

#[test]
fn literal_is_bounded_and_cannot_escape_or_choose_another_site() {
    assert!(valid_prefix(&"a".repeat(48)));
    assert!(valid_prefix("Try 1-2: "));
    for bad in [
        "",
        "  ",
        "42",
        &"a".repeat(49),
        "A\n",
        "A\r",
        "A\0",
        "A\\",
        "`A`",
        "A'",
        "A\"; print(1)",
        "{A}",
        "A\u{202e}",
    ] {
        assert_eq!(rewrite(SOURCE, bad), Err(CaptureError::Unsupported));
    }
    for bad in [
        SOURCE.replace(MARKER, ""),
        SOURCE.replace(MARKER, &format!("{MARKER}\n{MARKER}")),
        SOURCE.replace(MARKER, &format!("--[[\n{MARKER}\n]]")),
        SOURCE.replace(MARKER, &format!("local s = [=[\n{MARKER}\n]=]")),
        SOURCE.replace(MARKER, &format!("if true then\n{MARKER}\nend")),
        SOURCE.replace(MARKER, &format!("{MARKER} -- other")),
        SOURCE.replace(
            MARKER,
            &format!("{MARKER}\nlocal DISABLED_REASON_PREFIX='other'"),
        ),
        SOURCE.replace(MARKER, "local DISABLED_REASON_PREFIX = \"Existing: \""),
    ] {
        assert_eq!(rewrite(&bad, PREFIX), Err(CaptureError::Unsupported));
    }
    assert_eq!(
        rewrite(SOURCE, PREFIX).unwrap(),
        SOURCE.replace(MARKER, r#"local DISABLED_REASON_PREFIX = "Unavailable: ""#)
    );
}

#[test]
fn requires_actual_pick_and_positive_unique_reason_evidence() {
    for source in [
        SOURCE.replace(", reason_display = \"disabled_reason_prefix\"", ""),
        SOURCE.replace(
            "ui.text(props.id)",
            r#"ui.text { props.id, reason_display = "disabled_reason_prefix" }"#,
        ),
        SOURCE.replace(r#"false, "unavailable""#, r#"true, "available""#),
    ] {
        let (_dir, mut ws) = project(&source);
        let draw = pick(&mut ws, A);
        assert_eq!(
            PrefixEdit::propose(&ws, &draw, A, "sample", &source, PREFIX).err(),
            Some(CaptureError::Denied)
        );
    }
    let (_dir, ws) = project(SOURCE);
    let rev = ws.component_revision(A.owner, A).unwrap();
    let direct = ws.capture_component(A.owner, &rev, A).unwrap();
    assert_eq!(
        PrefixEdit::propose(&ws, &direct, A, "sample", SOURCE, PREFIX).err(),
        Some(CaptureError::Denied)
    );
}

#[test]
fn preview_rejects_changes_outside_the_reason_site() {
    for source in [
        SOURCE.replace("ui.text(props.id)", "ui.text(display)"),
        SOURCE.replace(
            "ui.text(props.id),\n            ui.text",
            "ui.text(display), ui.text",
        ),
    ] {
        let (_dir, mut ws) = project(&source);
        let draw = pick(&mut ws, A);
        let edit = PrefixEdit::propose(&ws, &draw, A, "sample", &source, PREFIX).unwrap();
        let captures = edit.capture(&ws, GRANTS).unwrap();
        assert_eq!(captures.preview(&ws).err(), Some(CaptureError::Unsupported));
    }
}

#[test]
fn review_checks_every_peer_and_undo_requires_exact_bytes_and_new_pick() {
    let (dir, mut ws) = project(SOURCE);
    let path = dir.path().join(FILE);
    let draw = pick(&mut ws, A);
    let edit = PrefixEdit::propose(&ws, &draw, A, "sample", SOURCE, PREFIX).unwrap();
    assert_eq!(
        edit.capture(&ws, &GRANTS[..2]).err(),
        Some(CaptureError::Denied)
    );
    let captures = edit.capture(&ws, GRANTS).unwrap();
    let (pending, job) = captures.prepare(&ws).unwrap();
    let (_, foreign) = captures.prepare(&ws).unwrap();
    let (other, _) = captures.prepare(&ws).unwrap();
    assert_eq!(
        other.finish(foreign.run().unwrap()).err(),
        Some(CaptureError::Stale)
    );
    let worker = std::thread::spawn(move || job.run());
    ws.send(B.owner, B.owner, Data::from("New peer"));
    let preview = pending.finish(worker.join().unwrap().unwrap()).unwrap();
    assert_eq!(ws.component_revision(A.owner, A).unwrap(), draw.revision());
    assert_eq!(
        preview.approve(&ws, SOURCE).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), SOURCE);

    let captures = edit.capture(&ws, GRANTS).unwrap();
    assert_eq!(
        captures
            .preview(&ws)
            .unwrap()
            .approve(&ws, &format!("{SOURCE}\n"))
            .err(),
        Some(CaptureError::Stale)
    );
    let preview = captures.preview(&ws).unwrap();
    assert!(
        matches!(preview.view(B.owner), Some(Node::Stack(row)) if row.children.iter().any(|n| matches!(n, Node::Text(t) if t.text == "Unavailable: New peer")))
    );
    let (patch, undo) = preview.approve(&ws, SOURCE).unwrap();
    let undo = undo.unwrap();
    let applied = patch.apply_to(SOURCE).unwrap();
    assert_eq!(undo.source(), applied);
    assert!(undo.propose(&ws, &draw, A).is_err());

    fs::write(&path, &applied).unwrap();
    ws.reload();
    assert_eq!(undo.propose(&ws, &draw, A).err(), Some(CaptureError::Stale));
    let (_foreign_dir, mut foreign) = project(&applied);
    let other = pick(&mut foreign, A);
    assert_eq!(
        undo.propose(&foreign, &other, A).err(),
        Some(CaptureError::Denied)
    );
    let peer = pick(&mut ws, B);
    assert_eq!(
        undo.propose(&ws, &peer, B).err(),
        Some(CaptureError::Denied)
    );
    ws.send(A.owner, A.owner, Data::from("Needs sync"));
    let current = pick(&mut ws, A);
    let inverse = undo.propose(&ws, &current, A).unwrap();
    assert_eq!(inverse.prefix(), None);
    let captures = inverse.capture(&ws, GRANTS).unwrap();
    let preview = captures.preview(&ws).unwrap();
    assert!(
        matches!(preview.view(A.owner), Some(Node::Stack(row)) if row.children.iter().any(|n| matches!(n, Node::Text(t) if t.text == "Needs sync")))
    );
    let (patch, next) = preview.approve(&ws, &applied).unwrap();
    assert!(next.is_none());
    assert_eq!(patch.apply_to(&applied).unwrap(), SOURCE);

    fs::write(&path, format!("{applied}\n-- unrelated change")).unwrap();
    ws.reload();
    let current = pick(&mut ws, A);
    assert_eq!(
        undo.propose(&ws, &current, A).err(),
        Some(CaptureError::Stale)
    );
}
