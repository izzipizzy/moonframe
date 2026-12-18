//! The shipped Explorer and Inbox rows, through actual owner updates.
#![allow(clippy::unwrap_used)]

use {
    crate::{ActionPermission, ActionScope, Data, SemanticAction, Workspace},
    std::{fs, time::Instant},
    tempfile::TempDir,
};

const FILES: &str = "explorer#files";
const INBOX: &str = "inbox";
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn open(rows: usize) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["mods/explorer", "mods/inbox", "components"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    for (path, source) in [
        (
            "mods/explorer/main.luau",
            include_str!("../../../../../app/mods/explorer/main.luau"),
        ),
        (
            "components/file-icon.luau",
            include_str!("../../../../../app/components/file-icon.luau"),
        ),
        (
            "components/conversation-list.luau",
            include_str!("../../../../../app/components/conversation-list.luau"),
        ),
        (
            "components/count-bubble.luau",
            include_str!("../../../../../app/components/count-bubble.luau"),
        ),
        (
            "components/avatar.luau",
            include_str!("../../../../../app/components/avatar.luau"),
        ),
        ("style.luau", include_str!("../../../../../app/style.luau")),
        (
            "main.luau",
            r#"return mod {view=function()
            return ui.mount { "explorer", id="files", props={framed=true,id="files"} }
        end}"#,
        ),
    ] {
        fs::write(root.join(path), source).unwrap();
    }
    let inbox = include_str!("../../../../moonframe-docs/examples/inbox/owner.luau");
    fs::write(
        root.join("mods/inbox/main.luau"),
        inbox.replace("TOPIC", "private_mail"),
    )
    .unwrap();
    let mut ws = Workspace::open_for_window(root, false, None, [("messaging".into(), true)].into());
    let files = (1..=rows)
        .map(|i| {
            Data::map([
                ("name", Data::from(format!("file-{i}.rs"))),
                ("dir", false.into()),
                ("ignored", false.into()),
            ])
        })
        .collect();
    ws.set_host(
        "files",
        Data::map([
            ("root", "private_root".into()),
            ("path", "/private_root".into()),
            ("available", true.into()),
            ("dirs", Data::map([("", Data::List(files))])),
        ]),
    );
    let mail = (1..=rows)
        .map(|i| {
            Data::map([
                ("name", "Private person".into()),
                ("preview", "Private draft".into()),
                ("id", Data::from(format!("thread-{i}"))),
            ])
        })
        .collect();
    ws.set_host("private_mail", Data::List(mail));
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    for (owner, list) in [(FILES, "tree"), (INBOX, "threads")] {
        assert_eq!(ws.list(owner, list).unwrap().rows.len(), rows);
    }
    (dir, ws)
}

fn target(owner: &str, index: usize) -> SemanticAction {
    if owner == FILES {
        SemanticAction {
            action: "explorer.select".into(),
            id: format!("/private_root/file-{index}.rs"),
        }
    } else {
        SemanticAction {
            action: "inbox.open".into(),
            id: format!("thread-{index}"),
        }
    }
}

#[test]
#[ignore = "release cost of the actual rows, see plans/selection-reasons.md"]
fn costs() {
    let (_dir, mut ws) = open(32);
    for owner in [FILES, INBOX] {
        for i in 0..40 {
            let index = 1 + i % 2;
            let action = target(owner, index);
            let message = if owner == FILES {
                Data::map([("move", Data::Integer(index as i64))])
            } else {
                Data::map([("select", Data::from(action.id.as_str()))])
            };
            let start = Instant::now();
            ws.send(owner, owner, message);
            let update = start.elapsed();
            let start = Instant::now();
            let snapshot = ws.query_action(owner, SCOPE, &action).unwrap();
            let query = start.elapsed();
            let start = Instant::now();
            let report = ws.explain_row(owner, &action, false).unwrap();
            let explain = start.elapsed();
            assert!(snapshot.item.selected);
            assert_eq!(
                report.get("observed").unwrap().get("selected"),
                Some(&Data::Bool(true))
            );
            ws.take_outbox();
            if i >= 8 {
                println!(
                    "row_ns,{owner},{},{},{},{}",
                    i - 8,
                    update.as_nanos(),
                    query.as_nanos(),
                    explain.as_nanos()
                );
            }
        }
    }
}

fn check(ws: &Workspace, owner: &str, index: usize, expected: &str, selected: bool) -> String {
    let action = target(owner, index);
    let before = ws.views_run();
    let snapshot = ws.query_action(owner, SCOPE, &action).unwrap();
    assert_eq!(snapshot.item.selected, selected);
    assert!(!format!("{:?}", snapshot.data()).contains(expected));
    let report = ws.explain_row(owner, &action, false).unwrap();
    assert_eq!(before, ws.views_run());
    let observed = report.get("observed").unwrap();
    assert_eq!(observed.get("selected"), Some(&Data::Bool(selected)));
    let declaration = report.get("declared").unwrap().get("selection").unwrap();
    assert_eq!(
        declaration,
        &Data::map([
            ("predicate", Data::from(expected)),
            ("selected", Data::Bool(selected)),
        ])
    );
    let Data::List(unknown) = report.get("unknown").unwrap() else {
        panic!()
    };
    assert!(!unknown.contains(&Data::from("selection_predicate")));
    for key in ["winning_style", "allocated_bounds", "presentation"] {
        assert!(unknown.contains(&Data::from(key)));
    }
    let safe = format!("{report:?}");
    for secret in [
        "private_root",
        "file-",
        "private_mail",
        "thread-",
        "Private person",
        "Private draft",
    ] {
        assert!(!safe.contains(secret), "{safe}");
    }
    println!(
        "row,{owner},{index},{},{expected},{selected},{:?}",
        snapshot.revision,
        observed.get("source_line").unwrap()
    );
    snapshot.revision
}

fn press(ws: &mut Workspace, key: &str) {
    use crate::{Acting, ViewAct};
    let tree = ws.view_tree(FILES, &|_| true, &|_, _| None).unwrap();
    let filter = tree
        .nodes
        .iter()
        .find(|item| item.role == "textbox")
        .unwrap();
    let Acting::FieldKey {
        owner,
        msg: Some(msg),
        to: None,
        ..
    } = ws
        .view_act(
            FILES,
            &|_| true,
            &filter.reference,
            &ViewAct::Press(key.into()),
        )
        .unwrap()
    else {
        panic!("expected the Explorer filter's key binding")
    };
    assert_eq!(owner, FILES);
    ws.send(&owner, &owner, msg);
}

#[test]
fn cursor_takes_precedence_even_when_the_same_file_stays_highlighted() {
    let (_dir, mut ws) = open(2);
    let first = target(FILES, 1);
    let ready = check(&ws, FILES, 1, "selected_item", false);
    ws.invoke_action(FILES, SCOPE, &first, &ready).unwrap();
    let picked = check(&ws, FILES, 1, "selected_item", true);
    press(&mut ws, "down");
    let cursor = check(&ws, FILES, 1, "keyboard_cursor", true);
    assert_ne!(picked, cursor);
    assert_eq!(
        ws.invoke_action(FILES, SCOPE, &first, &picked),
        Err(crate::ActionError::Stale)
    );

    press(&mut ws, "down");
    check(&ws, FILES, 1, "keyboard_cursor", false);
    check(&ws, FILES, 2, "keyboard_cursor", true);
    press(&mut ws, "escape");
    check(&ws, FILES, 1, "selected_item", true);
    check(&ws, FILES, 2, "selected_item", false);
}

#[test]
fn inbox_declaration_tracks_the_open_conversation_only_in_the_built_window() {
    let (_dir, mut ws) = open(2);
    let second = target(INBOX, 2);
    let before = check(&ws, INBOX, 2, "open_item", false);
    ws.invoke_action(INBOX, SCOPE, &second, &before).unwrap();
    check(&ws, INBOX, 1, "open_item", false);
    let after = check(&ws, INBOX, 2, "open_item", true);
    assert_ne!(before, after);
    assert!(ws.set_list_window(INBOX, "threads", crate::ListWindow { start: 0, len: 1 }));
    assert!(ws.explain_row(INBOX, &second, false).is_err());
    assert!(ws.set_list_window(INBOX, "threads", crate::ListWindow { start: 1, len: 1 }));
    check(&ws, INBOX, 2, "open_item", true);
}

#[test]
fn selection_uses_closed_tokens_and_a_single_boolean() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    let render = |kind: &str, selection: &str| {
        fs::write(
            &file,
            format!(
                r#"return mod {{view=function()
            return ui.{kind} {{msg="click", semantic={{action="pick",id="id"}},
                class="tree-selected", {selection} }}
        end}}"#
            ),
        )
        .unwrap();
        Workspace::open(dir.path(), false)
    };
    let action = SemanticAction {
        action: "pick".into(),
        id: "id".into(),
    };
    for kind in ["row", "column", "item"] {
        let label = if kind == "item" {
            "label='item',"
        } else {
            ""
        };
        let plain = render(kind, &format!("{label} selected=true"));
        let report = plain.explain_row(crate::SHELL, &action, false).unwrap();
        assert!(report.get("declared").unwrap().get("selection").is_none());
        assert!(
            matches!(report.get("unknown"), Some(Data::List(keys)) if keys.contains(&Data::from("selection_predicate")))
        );
        let valid = render(
            kind,
            &format!(r#"{label} selection=ui.selection("open_item",false)"#),
        );
        assert!(
            !valid
                .query_action(crate::SHELL, SCOPE, &action)
                .unwrap()
                .item
                .selected
        );
        for invalid in [
            r#"selection=ui.selection("private-path",true)"#,
            r#"selection=ui.selection("open_item","yes")"#,
            r#"selection={predicate="open_item", selected=true, secret="private"}"#,
            r#"selected=true, selection=ui.selection("open_item",false)"#,
        ] {
            let ws = render(kind, &format!("{label} {invalid}"));
            assert!(!ws.problems().is_empty(), "{kind} accepted {invalid}");
            assert!(ws.explain_row(crate::SHELL, &action, false).is_err());
        }
    }
}
