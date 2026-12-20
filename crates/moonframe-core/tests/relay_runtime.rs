//! An inspected layout need not publish an operation or a conversation id.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        Action, ActionPermission, ActionScope, Data, Direction, Node, Stack, Workspace,
    },
    std::{fs, path::Path, time::Instant},
    tempfile::TempDir,
};

const LIST: &str = include_str!("../../../app/components/conversation-list.luau");
const SIDEBAR: &str = include_str!("../../../examples/relay/mods/sidebar/main.luau");
const MOUNT: &str = r#"return mod {view=function() return ui.mount "sidebar" end}"#;

fn candidate() -> String {
    let site = "local TIME_BELOW_MINIMUM = 0";
    assert_eq!(LIST.matches(site).count(), 1);
    LIST.replace(site, "local TIME_BELOW_MINIMUM = 280")
}

fn open(source: &str, sidebar: &str, shell: &str) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("mods/sidebar")).unwrap();
    fs::write(root.join("mods/sidebar/main.luau"), sidebar).unwrap();
    fs::write(root.join("main.luau"), shell).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join("components/conversation-list.luau"), source).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    for name in ["avatar", "count-bubble", "kbd", "pill-tabs", "search-field"] {
        let file = format!("components/{name}.luau");
        fs::copy(app.join(&file), root.join(&file)).unwrap();
    }
    let ws = Workspace::open_for_window(root, false, None, [("messaging".into(), true)].into());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn data(count: usize, selected: usize) -> Data {
    let rows = (0..count)
        .map(|i| {
            Data::map([
                ("id", format!("private-{i}").into()),
                ("name", format!("Example {i}").into()),
                (
                    "time",
                    if i == 1 {
                        Data::Nil
                    } else {
                        "9:41".into()
                    },
                ),
                ("preview", "Hi".into()),
                ("verified", true.into()),
                ("unread", 2_i64.into()),
                ("pinned", (i == 0).into()),
                ("archived", (i == 2).into()),
            ])
        })
        .collect();
    Data::map([
        ("conversations", Data::List(rows)),
        ("selected", format!("private-{selected}").into()),
        ("archived_open", true.into()),
        ("archived_count", 1_i64.into()),
    ])
}

fn stack(node: &Node) -> &Stack {
    let Node::Stack(stack) = node else {
        panic!("expected stack")
    };
    stack
}

fn collect<'a>(node: &'a Node, rows: &mut Vec<&'a Node>) {
    if let Node::Stack(s) = node {
        if s.look.class.iter().any(|c| c == "conversation-list-row") {
            rows.push(node);
        } else {
            for child in &s.children {
                collect(child, rows);
            }
        }
    }
}

fn rows<'a>(ws: &'a Workspace, owner: &str) -> Vec<&'a Node> {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let mut out = vec![];
    collect(ws.slot(owner).unwrap().view().unwrap(), &mut out);
    out
}

fn timestamp(node: &Node) -> bool {
    matches!(node, Node::Text(text) if text.text == "9:41")
}

fn placement(row: &Node, timed: bool, inline: bool) {
    let body = stack(&stack(row).children[1]);
    assert_eq!(body.direction, Direction::Column);
    let line = stack(&body.children[0]);
    assert_eq!(line.direction, Direction::Row);
    assert!(matches!(&line.children[0], Node::Text(t) if t.text.starts_with("Example")));
    assert_eq!(
        line.children.iter().filter(|n| timestamp(n)).count(),
        usize::from(timed && inline)
    );
    assert_eq!(
        body.children.len(),
        if timed && !inline {
            3
        } else {
            2
        }
    );
    assert_eq!(timestamp(&body.children[1]), timed && !inline);
    assert!(
        matches!(&stack(body.children.last().unwrap()).children[0], Node::Text(t) if t.text == "Hi")
    );
}

fn check(row: &Node, input: &str, width: Option<i64>, minimum: i64) {
    let inline = width.is_none_or(|w| w >= minimum);
    placement(row, true, inline);
    assert!(row.semantic_action().is_none());
    assert!(stack(row).key.is_none());
    assert!(row.has_public_layout());
    let report = row.public_layout().unwrap();
    assert_eq!(report.get("feature"), Some(&"time_inline".into()));
    assert_eq!(report.get("input"), Some(&Data::from(input)));
    assert_eq!(report.get("shown"), Some(&Data::Bool(inline)));
    assert_eq!(report.get("minimum"), Some(&Data::Integer(minimum)));
    assert_eq!(report.get("width").cloned(), width.map(Data::Integer));
    assert_eq!(
        report.get("comparison").cloned(),
        width.map(|_| Data::from(if inline {
            ">="
        } else {
            "<"
        }))
    );
    assert!(report.get("line").is_some());
    for secret in ["private", "Example", "9:41", "Hi", "select", ".luau"] {
        assert!(!format!("{report:?}").contains(secret));
    }
}

fn measure(ws: &mut Workspace, width: i64) {
    ws.send(
        "sidebar",
        "sidebar",
        Data::map([("pane", true.into()), ("width", width.into())]),
    );
}

#[test]
fn actual_sidebar_keeps_click_private_across_all_groups_and_widths() {
    for (source, minimum) in [(LIST.to_owned(), 0), (candidate(), 280)] {
        let (_dir, mut ws) = open(&source, SIDEBAR, MOUNT);
        ws.set_host("relay", data(4, 0));
        // The probe must be a sibling of the bordered content. Measuring
        // inside it reports 279 for a 280-point pane on GPUI.
        let root = stack(ws.slot("sidebar").unwrap().view().unwrap());
        assert!(root.look.class.is_empty());
        assert!(root.children.iter().any(|child| matches!(child,
            Node::Stack(s) if s.look.class.iter().any(|c| c == "rl-sidebar"))));
        assert!(root.children.iter().any(|child| matches!(child,
        Node::Stack(s) if s.measure == Some(Action::Send {
            to: None,
            msg: Data::map([("pane", true.into())]),
        }))));
        check(rows(&ws, "sidebar")[0], "unknown", None, minimum);
        for width in [260, 280, 320, 279] {
            measure(&mut ws, width);
            let built = rows(&ws, "sidebar");
            assert_eq!(built.len(), 4);
            for index in [0, 2, 3] {
                check(built[index], "measured", Some(width), minimum);
            }
            placement(built[1], false, true);
            assert!(!built[1].has_public_layout());
            assert!(built[1].public_layout().is_none());
            let first = stack(built[0]);
            assert!(first.selected);
            assert_eq!(
                first.action,
                Some(Action::Send {
                    to: None,
                    msg: Data::map([("select", "private-0".into())])
                })
            );
            let scope = ActionScope {
                namespace: None,
                permission: ActionPermission::Read,
            };
            assert!(
                ws.view_actions("sidebar", scope)
                    .unwrap()
                    .actions
                    .is_empty()
            );
        }
    }
}

#[test]
fn threshold_review_rejects_a_changed_fallback_even_when_measured() {
    let decision = |source: &str, width| {
        let (_dir, mut ws) = open(source, SIDEBAR, MOUNT);
        ws.set_host("relay", data(4, 0));
        measure(&mut ws, width);
        stack(rows(&ws, "sidebar")[0])
            .extras
            .layout
            .clone()
            .unwrap()
    };
    let next = candidate();
    for width in [260, 280, 320] {
        let old = decision(LIST, width);
        let new = decision(&next, width);
        assert_eq!(
            old.threshold_transition(&new, "time_inline", 0, 280),
            Some((true, width >= 280, true))
        );
        let different = decision(
            &next.replace("unknown_shown = true", "unknown_shown = false"),
            width,
        );
        assert!(
            old.threshold_transition(&different, "time_inline", 0, 280)
                .is_none()
        );
    }
}

#[test]
fn fixed_mount_takes_precedence_and_removes_measurement() {
    let mount = r#"return mod {view=function() return ui.mount {"sidebar",id="fixed",props={paneWidth=260}} end}"#;
    let (_dir, mut ws) = open(&candidate(), SIDEBAR, mount);
    ws.set_host("relay", data(4, 0));
    ws.send(
        "sidebar#fixed",
        "sidebar#fixed",
        Data::map([("pane", true.into()), ("width", 320_i64.into())]),
    );
    check(rows(&ws, "sidebar#fixed")[0], "prop", Some(260), 280);
    let root = stack(ws.slot("sidebar#fixed").unwrap().view().unwrap());
    assert!(
        !root
            .children
            .iter()
            .any(|n| matches!(n,Node::Stack(s) if s.measure.is_some()))
    );
}

#[test]
fn cached_rows_refresh_evidence_within_a_band_and_on_opt_out() {
    let shell = r#"local list = use "conversation-list"
return mod {view=function(_,app)
    return list {list_id="inbox",reuse_rows=true,adaptive_time=app.enabled,
        conversations=if app.relay then app.relay.conversations else {},
        pane_width=app.fixed, measured_width=app.sample}
end}"#;
    let (_dir, mut ws) = open(&candidate(), SIDEBAR, shell);
    ws.set_host("relay", data(4, 0));
    ws.set_host("enabled", true.into());
    for width in [260, 261, 280, 320, 260] {
        ws.set_host("sample", Data::Integer(width));
        let list = ws.list("shell", "inbox").unwrap();
        check(&list.rows[0], "measured", Some(width), 280);
        assert_eq!(
            list.row_height.height(0),
            if width < 280 {
                84.
            } else {
                64.
            }
        );
        placement(&list.rows[1], false, true);
    }
    ws.set_host("fixed", Data::Integer(260));
    check(
        &ws.list("shell", "inbox").unwrap().rows[0],
        "prop",
        Some(260),
        280,
    );
    ws.set_host("enabled", false.into());
    let row = &ws.list("shell", "inbox").unwrap().rows[0];
    placement(row, true, true);
    assert!(row.public_layout().is_none());
}

#[test]
fn ordinary_list_retains_keys_and_never_publishes_a_width() {
    for props in ["", "adaptive_time=false, pane_width=260,"] {
        let shell = format!(
            r#"local list = use "conversation-list"
return mod {{view=function(_,app)
    return list {{{props} conversations=if app.relay then app.relay.conversations else {{}}}}
end}}"#
        );
        let (_dir, mut ws) = open(&candidate(), SIDEBAR, &shell);
        ws.set_host("relay", data(4, 0));
        let row = rows(&ws, "shell")[0];
        placement(row, true, true);
        assert_eq!(stack(row).key.as_deref(), Some("c-private-0"));
        assert!(row.public_layout().is_none());
        assert!(row.semantic_action().is_none());
    }
}

#[test]
fn private_layout_stays_private_and_invalid_fallback_fails() {
    let shell = r#"return mod {view=function()
        return ui.row {layout=ui.width_decision {feature="caption",minimum=10,unknown_shown=true}}
    end}"#;
    let (dir, ws) = open(LIST, SIDEBAR, shell);
    let node = ws.slot("shell").unwrap().view().unwrap();
    assert!(!node.has_public_layout());
    assert!(node.public_layout().is_none());
    fs::write(
        dir.path().join("main.luau"),
        shell.replace("unknown_shown=true", "unknown_shown=1"),
    )
    .unwrap();
    assert!(!Workspace::open(dir.path(), false).problems().is_empty());
}

// Rotate the order to avoid giving one view every first or last sample.
// The two optional baseline files are unchanged copies from the base revision.
#[test]
#[ignore = "manual release timing of synthetic Relay publications"]
fn relay_cost() {
    let mut cases = Vec::new();
    if let Some(base) = std::env::var_os("RELAY_BASE") {
        let base = Path::new(&base);
        let list = fs::read_to_string(base.join("before.luau")).unwrap();
        let sidebar = fs::read_to_string(base.join("sidebar-before.luau")).unwrap();
        cases.push(("before", open(&list, &sidebar, MOUNT)));
    }
    cases.push(("inline", open(LIST, SIDEBAR, MOUNT)));
    cases.push(("below", open(&candidate(), SIDEBAR, MOUNT)));
    for (name, (_, ws)) in &mut cases {
        ws.set_host("relay", data(24, 0));
        if *name != "before" {
            measure(ws, 260);
        }
        let built = rows(ws, "sidebar");
        assert_eq!(built.len(), 24);
        placement(built[0], true, *name != "below");
    }
    let mut samples = vec![];
    for i in 0..220 {
        for (name, (_, ws)) in &mut cases {
            let next = data(24, 1 + i % 2);
            let t = Instant::now();
            ws.set_host("relay", next);
            let elapsed = t.elapsed().as_nanos();
            let built = rows(ws, "sidebar");
            assert_eq!(built.len(), 24);
            assert_eq!(stack(built[1]).selected, i % 2 == 0);
            if i >= 20 {
                samples.push((i - 20, *name, elapsed));
            }
        }
        cases.rotate_left(1);
    }
    for (i, name, ns) in samples {
        println!("relay_ns,{i},{name},{ns}");
    }
}
