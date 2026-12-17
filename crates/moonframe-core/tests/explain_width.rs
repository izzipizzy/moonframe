//! The checked control and its optional content share one live decision.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, Data, ListWindow, Node, SemanticAction,
        Workspace,
    },
    std::{fs, time::Instant},
    tempfile::TempDir,
};

const OWNER: &str = "explorer#files";
const SOURCE: &str = include_str!("../../../app/mods/explorer/main.luau");
const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};

fn open(source: &str, props: &str, count: usize) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("mods/explorer")).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join("mods/explorer/main.luau"), source).unwrap();
    fs::write(
        root.join("components/file-icon.luau"),
        include_str!("../../../app/components/file-icon.luau"),
    )
    .unwrap();
    fs::write(
        root.join("style.luau"),
        include_str!("../../../app/style.luau"),
    )
    .unwrap();
    fs::write(
        root.join("main.luau"),
        format!(
            r#"return mod {{view=function()
        return ui.mount {{"explorer", id="files", props={{id="files", {props}}}}}
    end}}"#
        ),
    )
    .unwrap();
    let mut ws = Workspace::open(root, false);
    let rows = (0..count)
        .map(|i| {
            Data::map([
                ("name", Data::from(format!("private-{i}.rs"))),
                ("dir", false.into()),
                ("ignored", false.into()),
                (
                    "size",
                    if i == count - 1 {
                        Data::Nil
                    } else {
                        123_i64.into()
                    },
                ),
            ])
        })
        .collect();
    ws.set_host(
        "files",
        Data::map([
            ("root", "private".into()),
            ("path", "/private".into()),
            ("available", true.into()),
            ("dirs", Data::map([("", Data::List(rows))])),
        ]),
    );
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn file(index: usize) -> SemanticAction {
    SemanticAction {
        action: "explorer.select".into(),
        id: format!("/private/private-{index}.rs"),
    }
}

fn measure(ws: &mut Workspace, width: f64) {
    ws.send(
        OWNER,
        OWNER,
        Data::map([("pane", true.into()), ("width", width.into())]),
    );
}

fn report(ws: &Workspace, target: &SemanticAction) -> Data {
    let revision = ws.query_action(OWNER, READ, target).unwrap().revision;
    let report = ws
        .explain_action(OWNER, READ, target, &revision, None)
        .unwrap();
    assert_eq!(ws.explain_row(OWNER, target, false).unwrap(), report);
    assert!(!format!("{report:?}").contains("private"));
    report.get("declared").unwrap().clone()
}

fn has_size(node: &Node) -> bool {
    match node {
        Node::Stack(stack) => stack.children.iter().any(has_size),
        Node::Text(text) => text.text == "123 B",
        _ => false,
    }
}

fn check(ws: &Workspace, input: &str, width: Option<Data>, shown: bool) {
    let draws = ws.views_run();
    let row = &ws.list(OWNER, "tree").unwrap().rows[0];
    assert_eq!(row.semantic_action(), Some(&file(0)));
    assert!(row.has_public_layout());
    assert_eq!(has_size(row), shown);
    let declared = report(ws, &file(0));
    let layout = declared.get("layout").unwrap();
    assert_eq!(layout.get("feature"), Some(&Data::from("file_size")));
    assert_eq!(layout.get("input"), Some(&Data::from(input)));
    assert_eq!(layout.get("width"), width.as_ref());
    assert_eq!(layout.get("minimum"), Some(&Data::Integer(240)));
    assert_eq!(layout.get("shown"), Some(&Data::Bool(shown)));
    assert_eq!(
        layout.get("comparison").cloned(),
        width.map(|_| Data::from(if shown {
            ">="
        } else {
            "<"
        }))
    );
    for (field, needle) in [
        ("line", "ui.width_decision"),
        ("minimum_line", "local SIZE_MIN_WIDTH = 240"),
    ] {
        let index = SOURCE
            .lines()
            .position(|line| line.contains(needle))
            .unwrap();
        assert_eq!(
            layout.get(field),
            Some(&Data::Integer(index as i64 + 1)),
            "{layout:?}"
        );
    }
    assert!(report(ws, &file(1)).get("layout").is_none());
    assert_eq!(ws.views_run(), draws);
}

#[test]
fn explorer_measured_and_pending_decisions_follow_the_built_row() {
    let (_dir, mut ws) = open(SOURCE, "framed=true", 2);
    check(&ws, "unknown", None, false);
    let old = ws.query_action(OWNER, READ, &file(0)).unwrap();
    measure(&mut ws, 239.);
    check(&ws, "measured", Some(Data::Integer(239)), false);
    assert_eq!(
        ws.explain_action(OWNER, READ, &file(0), &old.revision, None),
        Err(ActionError::Stale)
    );
    measure(&mut ws, 240.);
    check(&ws, "measured", Some(Data::Integer(240)), true);
    assert!(ws.set_list_window(OWNER, "tree", ListWindow { start: 1, len: 1 }));
    assert!(ws.explain_row(OWNER, &file(0), false).is_err());
    assert!(ws.set_list_window(OWNER, "tree", ListWindow { start: 0, len: 2 }));
    check(&ws, "measured", Some(Data::Integer(240)), true);
}

#[test]
fn explorer_fixed_inputs_take_precedence_without_inventing_a_band_width() {
    for (props, input, width, shown) in [
        (
            "paneWidth=239, showSizes=true",
            "prop",
            Some(Data::Integer(239)),
            false,
        ),
        (
            "paneWidth=240.5, showSizes=false",
            "prop",
            Some(Data::Number(240.5)),
            true,
        ),
        ("paneWidth=-1, showSizes=false", "band", None, false),
        ("showSizes=true", "band", None, true),
        (
            "paneWidth='239', showSizes=1",
            "measured",
            Some(Data::Integer(310)),
            true,
        ),
    ] {
        let (_dir, mut ws) = open(SOURCE, &format!("framed=true, {props}"), 2);
        measure(&mut ws, 310.);
        check(&ws, input, width, shown);
    }
    let (_dir, ws) = open(SOURCE, "framed=false, paneWidth=300", 2);
    assert!(report(&ws, &file(0)).get("layout").is_none());
}

fn shell(body: &str) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.luau"),
        format!("return mod {{view=function(_, app)\n{body}\nend}}"),
    )
    .unwrap();
    let ws = Workspace::open(dir.path(), false);
    (dir, ws)
}

#[test]
fn private_toolbar_caption_needs_a_distinct_revision_bound_grant() {
    let (_dir, mut ws) = shell(
        r#"
        local caption = ui.width_decision {feature="caption", minimum=86, prop=app.secret}
        return ui.action("compose", "mail", ui.button {
            label=if caption.shown then "New message" else "+", layout=caption
        })"#,
    );
    ws.set_host("secret", 83_i64.into());
    let target = SemanticAction {
        action: "compose".into(),
        id: "mail".into(),
    };
    let button = |ws: &Workspace| {
        let node = ws.slot("shell").unwrap().view().unwrap();
        assert!(!node.has_public_layout());
        let Node::Button(button) = node else {
            panic!("expected compose button")
        };
        button.label.clone()
    };
    assert_eq!(button(&ws), "+");
    let revision = ws.query_action("shell", READ, &target).unwrap().revision;
    for report in [
        ws.explain_action("shell", READ, &target, &revision, None)
            .unwrap(),
        ws.explain_action("shell", READ, &target, &revision, Some("caption"))
            .unwrap(),
        ws.explain_action("shell", READ, &target, &revision, Some("layout.other"))
            .unwrap(),
        ws.explain_row("shell", &target, true).unwrap(),
    ] {
        assert!(report.get("declared").unwrap().get("layout").is_none());
        assert!(!format!("{report:?}").contains("caption"));
    }
    let grant = Some("layout.caption");
    let report = ws
        .explain_action("shell", READ, &target, &revision, grant)
        .unwrap();
    let layout = report.get("declared").unwrap().get("layout").unwrap();
    assert_eq!(layout.get("width"), Some(&Data::Integer(83)));
    assert_eq!(layout.get("shown"), Some(&Data::Bool(false)));
    assert!(layout.get("minimum_line").is_none());
    assert!(!format!("{report:?}").contains("secret"));
    ws.set_host("secret", 101_i64.into());
    assert_eq!(button(&ws), "New message");
    assert_eq!(
        ws.explain_action("shell", READ, &target, &revision, grant),
        Err(ActionError::Stale)
    );
}

#[test]
fn ambiguous_or_missing_constant_has_no_minimum_site() {
    for source in [
        SOURCE.replace(
            "local SIZE_MIN_WIDTH = 240",
            "local SIZE_MIN_WIDTH = 270\nlocal SIZE_MIN_WIDTH = 240",
        ),
        SOURCE.replace(
            "local SIZE_MIN_WIDTH = 240",
            "local SIZE_MIN_WIDTH = 120 * 2",
        ),
    ] {
        let (_dir, ws) = open(&source, "framed=true, paneWidth=239", 2);
        let declared = report(&ws, &file(0));
        let layout = declared.get("layout").unwrap();
        assert_eq!(layout.get("width"), Some(&Data::Integer(239)));
        assert!(layout.get("line").is_some());
        assert!(layout.get("minimum_line").is_none());
    }
}

#[test]
fn threshold_review_requires_the_same_public_rule_and_operand() {
    let decision = |source: &str, props: &str| {
        let (_dir, ws) = open(source, props, 2);
        let row = &ws.list(OWNER, "tree").unwrap().rows[0];
        let Node::Stack(stack) = row else {
            panic!("expected file row")
        };
        stack.extras.layout.clone().unwrap()
    };
    let next = SOURCE.replace("local SIZE_MIN_WIDTH = 240", "local SIZE_MIN_WIDTH = 220");
    let props = "framed=true, paneWidth=239";
    let before = decision(SOURCE, props);
    let after = decision(&next, props);
    assert_eq!(
        before.threshold_transition(&after, "file_size", 240, 220),
        Some((false, true, false))
    );
    assert_eq!(
        after.threshold_transition(&before, "file_size", 220, 240),
        Some((true, false, false))
    );
    assert!(
        before
            .threshold_transition(&after, "other", 240, 220)
            .is_none()
    );
    for other in [
        decision(&next, "framed=true, paneWidth=238"),
        decision(&next, "framed=true, showSizes=true"),
        decision(&next, "framed=true"),
        decision(&next.replace("public = true", "public = false"), props),
        decision(
            &next.replace("constant = \"SIZE_MIN_WIDTH\"", "constant = \"OTHER\""),
            props,
        ),
        decision(&format!("\n{next}"), props),
    ] {
        assert!(
            before
                .threshold_transition(&other, "file_size", 240, 220)
                .is_none()
        );
    }
}

#[test]
fn rejects_forged_or_malformed_evidence() {
    for invalid in [
        "{feature='hint',shown=true,line=5}",
        "ui.width_decision {feature='a/path', minimum=0}",
        "ui.width_decision {feature='hint', minimum=0/0}",
        "ui.width_decision {feature='hint', minimum=-1}",
        "ui.width_decision {feature='hint', minimum=1, public=1}",
        "ui.width_decision {feature='hint', minimum=1, constant='path.txt'}",
    ] {
        let (_dir, ws) = shell(&format!(
            "return ui.action('go','id',ui.row {{layout={invalid}}})"
        ));
        assert!(!ws.problems().is_empty(), "accepted {invalid}");
    }
}

// Run the same test binary workload on both revisions. A forced width
// message changes state on every draw, with no tracing or native host.
#[test]
#[ignore = "manual Explorer redraw and inspection timing"]
fn width_cost() {
    let (_dir, mut ws) = open(SOURCE, "framed=true", 25);
    ws.set_list_window(OWNER, "tree", ListWindow { start: 0, len: 24 });
    let target = file(0);
    for i in 0..330 {
        let start = Instant::now();
        measure(
            &mut ws,
            if i % 2 == 0 {
                238.
            } else {
                239.
            },
        );
        let draw = start.elapsed().as_nanos();
        assert_eq!(ws.list(OWNER, "tree").unwrap().rows.len(), 24);
        let rev = ws.query_action(OWNER, READ, &target).unwrap().revision;
        let start = Instant::now();
        std::hint::black_box(ws.explain_action(OWNER, READ, &target, &rev, None).unwrap());
        let explain = start.elapsed().as_nanos();
        if i >= 30 {
            println!("width_cost,{i},{draw},{explain}");
        }
    }
}
