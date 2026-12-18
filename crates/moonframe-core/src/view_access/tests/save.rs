//! Drive the shipped mod and inspect the actual requests before replying.
mod costs;

use {
    crate::{
        Acting, ActionError, AppLayer, DEVTOOLS, Data, Devtools, Input, Request, Roots,
        SemanticAction, ViewAct, Workspace, view_access::tests::OPERATE,
    },
    std::{fs, path::Path},
};

const ORIGINAL: &str =
    "return mod {title='private original',view=function() return ui.text 'temp' end}";
const FIRST: &str = "return mod {title='private first',view=function() return ui.text 'temp' end}";
const NEXT: &str = "return mod {title='private next',view=function() return ui.text 'temp' end}";

fn target() -> SemanticAction {
    SemanticAction {
        action: "devtools.save".into(),
        id: "source".into(),
    }
}

fn field(ws: &Workspace, act: ViewAct) -> Acting {
    let tree = ws.view_tree(DEVTOOLS, &|_| true, &|_, _| None).unwrap();
    let editor = tree
        .nodes
        .iter()
        .find(|node| node.role == "textbox")
        .unwrap();
    ws.view_act(DEVTOOLS, &|_| true, &editor.reference, &act)
        .unwrap()
}

fn type_text(ws: &mut Workspace, value: &str) {
    let Acting::Fill {
        owner,
        change: Some(change),
        text,
        ..
    } = field(ws, ViewAct::Fill(value.into()))
    else {
        panic!("expected editor change")
    };
    ws.send(&owner, &owner, Input::message(&change, &text));
}

fn assert_editor(ws: &Workspace, expected: &str) {
    // Inspect the value a fresh editor would receive, without a live field
    // overriding the mod's draw.
    let tree = ws.view_tree(DEVTOOLS, &|_| true, &|_, _| None).unwrap();
    let editor = tree
        .nodes
        .iter()
        .find(|node| node.role == "textbox")
        .unwrap();
    assert_eq!(editor.value.as_deref(), Some(expected));
}

fn shortcut(ws: &mut Workspace, value: Option<&str>) {
    let Acting::FieldKey {
        owner,
        msg: Some(msg),
        to: None,
        ..
    } = field(ws, ViewAct::Press("secondary-s".into()))
    else {
        panic!("expected local field shortcut")
    };
    assert_eq!(
        msg,
        Data::map([("action", "devtools.save".into()), ("id", "source".into())])
    );
    let message = match value {
        Some(text) => Input::message(&msg, text),
        None => msg,
    };
    ws.send(&owner, &owner, message);
}

fn check(ws: &Workspace, reason: &str, enabled: bool) -> String {
    let slot = ws.slot(DEVTOOLS).unwrap();
    assert!(
        slot.error().is_none() && slot.broken().is_empty(),
        "{:?}",
        ws.problems()
    );
    let snapshot = ws.query_action(DEVTOOLS, OPERATE, &target()).unwrap();
    assert_eq!(snapshot.item.disabled, !enabled);
    assert!(snapshot.item.supported);
    let report = ws.explain_row(DEVTOOLS, &target(), false).unwrap();
    let observed = report.get("observed").unwrap();
    assert_eq!(observed.get("disabled"), Some(&Data::Bool(!enabled)));
    assert_eq!(observed.get("module_path"), Some(&Data::Nil));
    let action = report.get("declared").unwrap().get("action").unwrap();
    assert_eq!(action.get("reason"), Some(&Data::from(reason)));
    assert_eq!(action.get("enabled"), Some(&Data::Bool(enabled)));
    assert_eq!(
        action.get("effects"),
        Some(&Data::List(vec!["write".into(), "reload".into()]))
    );
    let source = fs::read_to_string(slot.source().unwrap()).unwrap();
    for (info, expected) in [
        (action, "ui.declare_action"),
        (observed, "ui.button { \"Save\""),
    ] {
        let line = usize::try_from(info.get("source_line").unwrap().as_i64().unwrap()).unwrap();
        assert!(source.lines().nth(line - 1).unwrap().contains(expected));
    }
    let public = format!(
        "{:?} {:?}",
        snapshot.data(),
        ws.view_actions(DEVTOOLS, OPERATE).unwrap().data()
    );
    for forbidden in ["private", "main.luau", "reason", "effects", "source_line"] {
        assert!(!public.contains(forbidden), "{public}");
    }
    assert!(!format!("{report:?}").contains("private"));
    snapshot.revision
}

fn open_source(dir: &Path) -> Workspace {
    open_project(dir, ORIGINAL)
}

fn open_project(dir: &Path, original: &str) -> Workspace {
    let file = dir.join("main.luau");
    fs::write(&file, original).unwrap();
    let path = file.to_str().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    let roots = Roots::bundled(root, vec![], AppLayer {
        path: dir.into(),
        keep: vec![DEVTOOLS.into()],
    });
    let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        Data::map([("select_tab", "source".into())]),
    );
    ws.app_topic(
        "selection",
        DEVTOOLS,
        Data::map([
            ("mod", "shell".into()),
            ("file", path.into()),
            ("element", "private pick".into()),
        ]),
    );
    check(&ws, "no_text", false);
    let receipt = take_read(&mut ws, path);
    answer(
        &mut ws,
        receipt,
        "text",
        fs::read_to_string(&file).unwrap().into(),
    );
    ws
}

fn take_read(ws: &mut Workspace, path: &str) -> Data {
    let mut reads = ws
        .take_requests()
        .into_iter()
        .filter_map(|(owner, request)| {
            if let Request::Devtools(Devtools::Read { path: read, reply }) = request {
                assert_eq!(owner, DEVTOOLS);
                assert_eq!(read, path);
                Some(reply)
            } else {
                None
            }
        });
    let reply = reads.next().unwrap();
    assert!(reads.next().is_none());
    reply
}

fn answer(ws: &mut Workspace, receipt: Data, key: &str, value: Data) {
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        crate::with_fields(&receipt, [(key.to_owned(), value)].into()),
    );
}

fn take_save(ws: &mut Workspace, path: &str, expected: &str) -> (String, Data) {
    let requests = ws.take_requests();
    let [
        (
            owner,
            Request::Devtools(Devtools::Save {
                path: dest,
                text,
                reply,
            }),
        ),
    ] = requests.as_slice()
    else {
        panic!("expected exactly one save request")
    };
    assert_eq!(owner, DEVTOOLS);
    assert_eq!(dest, path);
    assert_eq!(reply.get("saved"), Some(&Data::from(path)));
    assert_eq!(text, expected);
    (text.clone(), reply.clone())
}

fn complete(ws: &mut Workspace, file: &Path, (text, receipt): (String, Data)) {
    fs::write(file, text).unwrap();
    answer(ws, receipt, "ok", true.into());
}

#[test]
fn devtools_save_tracks_the_in_flight_snapshot_across_both_routes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    let path = file.to_str().unwrap();
    let mut ws = open_source(dir.path());
    let clean = check(&ws, "clean", false);
    assert_eq!(
        ws.invoke_action(DEVTOOLS, OPERATE, &target(), &clean),
        Err(ActionError::Disabled)
    );
    shortcut(&mut ws, Some(FIRST));
    assert!(ws.take_requests().is_empty());
    let clean = check(&ws, "clean", false);
    let (_, mut watch) = ws
        .subscribe_action(DEVTOOLS, OPERATE, &target(), &clean)
        .unwrap();
    type_text(&mut ws, FIRST);
    let dirty = check(&ws, "dirty", true);
    assert!(!watch.observe(&ws, OPERATE).unwrap().unwrap().item.disabled);
    ws.invoke_action(DEVTOOLS, OPERATE, &target(), &dirty)
        .unwrap();
    check(&ws, "saving", false);
    assert!(watch.observe(&ws, OPERATE).unwrap().unwrap().item.disabled);
    let pending = take_save(&mut ws, path, FIRST);
    type_text(&mut ws, NEXT);
    ws.send(DEVTOOLS, DEVTOOLS, Data::from("revert"));
    assert!(ws.take_requests().is_empty());
    assert_editor(&ws, NEXT);
    let busy = check(&ws, "saving", false);
    assert!(watch.observe(&ws, OPERATE).unwrap().is_none());
    assert_eq!(
        ws.invoke_action(DEVTOOLS, OPERATE, &target(), &busy),
        Err(ActionError::Disabled)
    );
    shortcut(&mut ws, None);
    assert!(ws.take_requests().is_empty());
    complete(&mut ws, &file, pending);
    check(&ws, "dirty", true);
    assert_editor(&ws, NEXT);
    ws.take_requests();
    // A field value attached to the shortcut must not replace the newer edit.
    shortcut(&mut ws, Some(FIRST));
    check(&ws, "saving", false);
    let pending = take_save(&mut ws, path, NEXT);
    complete(&mut ws, &file, pending);
    check(&ws, "clean", false);
    ws.reload();
    assert_eq!(
        ws.slot(crate::SHELL)
            .unwrap()
            .meta()
            .unwrap()
            .title
            .as_deref(),
        Some("private next")
    );
    check(&ws, "clean", false);

    type_text(&mut ws, FIRST);
    ws.take_requests();
    ws.send(DEVTOOLS, DEVTOOLS, Data::from("save"));
    let (_, receipt) = take_save(&mut ws, path, FIRST);
    check(&ws, "saving", false);
    answer(&mut ws, receipt, "error", "private error".into());
    check(&ws, "dirty", true);
    shortcut(&mut ws, None);
    take_save(&mut ws, path, FIRST);
}

#[test]
fn a_revert_only_replaces_the_draft_if_the_read_succeeds_without_new_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let file = dir.path().join("main.luau");
    let path = file.to_str().unwrap();
    let revert = |ws: &mut Workspace| {
        ws.send(DEVTOOLS, DEVTOOLS, "revert".into());
        take_read(ws, path)
    };
    type_text(&mut ws, FIRST);
    let failed = revert(&mut ws);
    answer(&mut ws, failed, "error", "read failed".into());
    assert_editor(&ws, FIRST);
    check(&ws, "dirty", true);
    let old = revert(&mut ws);
    type_text(&mut ws, NEXT);
    let retry = revert(&mut ws);
    answer(&mut ws, old, "text", FIRST.into());
    assert_editor(&ws, NEXT);
    check(&ws, "dirty", true);
    answer(
        &mut ws,
        retry,
        "text",
        fs::read_to_string(&file).unwrap().into(),
    );
    assert_editor(&ws, ORIGINAL);
    check(&ws, "clean", false);
}

#[test]
fn revisiting_the_same_file_rejects_old_receipts_and_other_mods() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    let other = dir.path().join("other.luau");
    let path = file.to_str().unwrap();
    let mut ws = open_source(dir.path());
    let pick = |ws: &mut Workspace, file: &Path| {
        let path = file.to_str().unwrap();
        ws.app_topic(
            "selection",
            DEVTOOLS,
            Data::map([("mod", "shell".into()), ("file", path.into())]),
        );
        take_read(ws, path)
    };
    type_text(&mut ws, FIRST);
    shortcut(&mut ws, None);
    let (_, old_save) = take_save(&mut ws, path, FIRST);
    pick(&mut ws, &other);
    let old_read = pick(&mut ws, &file);
    pick(&mut ws, &other);
    let current = pick(&mut ws, &file);
    answer(&mut ws, old_read, "text", FIRST.into());
    check(&ws, "no_text", false);
    answer(&mut ws, current, "text", ORIGINAL.into());
    ws.send(
        crate::SHELL,
        DEVTOOLS,
        Input::message(&"edit".into(), FIRST),
    );
    assert_editor(&ws, ORIGINAL);
    type_text(&mut ws, NEXT);
    ws.send(crate::SHELL, DEVTOOLS, "save".into());
    assert!(ws.take_requests().is_empty());
    shortcut(&mut ws, None);
    let (_, current) = take_save(&mut ws, path, NEXT);
    answer(&mut ws, old_save, "ok", true.into());
    check(&ws, "saving", false);
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        Data::map([("cancel_source", true.into())]),
    );
    answer(&mut ws, current, "ok", true.into());
    check(&ws, "dirty", true);
    assert_editor(&ws, NEXT);
}

#[test]
fn declarations_reject_unbounded_metadata_and_conflicting_availability() {
    for (reason, effects, disabled) in [
        ("private text", r#""write""#, false),
        ("dirty", r#""/private/path""#, false),
        ("dirty", r#""write","write""#, false),
        ("dirty", r#""write""#, true),
    ] {
        let source = format!(
            r#"return mod {{ view = function()
            local action = ui.declare_action {{
                action = "doc.save", id = "draft", effects = {{ {effects} }},
                available = function() return true, "{reason}" end,
            }}
            local button = action.button(nil, ui.button "Save")
            button.disabled = {disabled}
            return ui.column {{button}}
        end }}"#
        );
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("main.luau"), source).unwrap();
        let ws = Workspace::open(dir.path(), false);
        let problem = ws
            .slot(crate::SHELL)
            .unwrap()
            .broken()
            .first()
            .unwrap()
            .to_string();
        assert!(
            problem.contains(if disabled {
                "disabled"
            } else {
                "declaration"
            }),
            "{problem}"
        );
    }
}
