//! Isolate the two tree-dependent parts of capture on the same Luau owner
//! and library as the host journey. No live renderer or worker in this split.
use {
    crate::{
        Workspace,
        workspace::capture::collect::{Budget, MAX_BYTES, check_view_budget, tests::app},
    },
    std::{fmt::Write, hint::black_box, sync::Arc, time::Instant},
};

#[test]
#[ignore = "manual timing for scripts/explorer/capture-budget"]
fn split() {
    let template = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../moonframe/examples/review/scale.rs"
    ))
    .split_once("const OWNER: &str = r#\"")
    .unwrap()
    .1
    .split_once("\"#;")
    .unwrap()
    .0;
    for (layout, rows) in [("dense", 8), ("dense", 96), ("virtual", 1024)] {
        let dense = layout == "dense";
        let owner = template
            .replace("PANE", "first")
            .replace("ROW_COUNT", &rows.to_string())
            .replace(
                "SCROLL",
                if dense {
                    "true"
                } else {
                    "false"
                },
            )
            .replace(
                "LIST_ID",
                if dense {
                    ""
                } else {
                    "list_id=\"threads\","
                },
            );
        let dir = app(&[
            ("main.luau", &owner),
            (
                "style.luau",
                include_str!("../../../../../../../app/style.luau"),
            ),
            (
                "components/conversation-list.luau",
                include_str!("../../../../../../../app/components/conversation-list.luau"),
            ),
            (
                "components/avatar.luau",
                include_str!("../../../../../../../app/components/avatar.luau"),
            ),
            (
                "components/count-bubble.luau",
                include_str!("../../../../../../../app/components/count-bubble.luau"),
            ),
        ]);
        let ws = Workspace::open_with_capabilities(
            dir.path(),
            false,
            None,
            [("messaging".to_owned(), true)].into(),
        );
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let tree = ws.slot("shell").unwrap().view().unwrap();
        let mut budget = Budget(MAX_BYTES);
        write!(budget, "{tree:?}").unwrap();
        let bytes = MAX_BYTES - budget.0;
        assert_count(tree);
        assert!(bytes > rows.min(64) * 1000);
        for pass in 0..=12 {
            let debug = || {
                let start = Instant::now();
                let mut sink = Budget(MAX_BYTES);
                write!(sink, "{:?}", black_box(tree)).unwrap();
                let time = start.elapsed().as_nanos();
                assert_eq!(MAX_BYTES - sink.0, bytes);
                time
            };
            let guard = || {
                let start = Instant::now();
                check_view_budget(black_box(tree)).unwrap();
                start.elapsed().as_nanos()
            };
            let (old, new) = if pass % 2 == 0 {
                (debug(), guard())
            } else {
                let new = guard();
                (debug(), new)
            };
            let start = Instant::now();
            let copy = Arc::new(black_box(tree).clone());
            let clone = start.elapsed().as_nanos();
            assert_eq!(&*copy, tree);
            eprintln!("budget_split {layout} {rows} {bytes} {pass} {old} {new} {clone}");
        }
    }
}

fn assert_count(tree: &crate::Node) {
    let mut old = Budget(usize::MAX);
    write!(old, "{tree:?}").unwrap();
    let bytes = usize::MAX - old.0;
    let mut exact = Budget(bytes);
    exact.node(tree).unwrap();
    assert_eq!(exact.0, 0);
    assert_eq!(
        Budget(bytes - 1).node(tree),
        Err(crate::CaptureError::Limit)
    );
}

#[test]
fn count_matches_compact_debug_for_escaped_text_nested_actions_and_fallback() {
    use crate::{Action, Data, Node, Text};
    let dir = app(&[(
        "main.luau",
        r#"return mod { view = function()
        return ui.column { grow=true, ui.list { id="items", count=5, row_height=20,
            row=function(i) return ui.row { ui.text(tostring(i)), ui.spacer() } end } }
    end }"#,
    )]);
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let mut tree = ws.slot("shell").unwrap().view().unwrap().clone();
    assert_count(&tree);
    let Node::Stack(stack) = &mut tree else {
        panic!("column")
    };
    assert!(matches!(stack.children.first(), Some(Node::List(_))));
    let payload = "\0\n\t\u{7f}\\\"\u{0301}👩‍💻東京\u{10ffff}".to_owned();
    stack.look.style.padding.top = Some(-0.0);
    stack.look.style.opacity = Some(0.25);
    stack.look.style.clip = Some(true);
    stack.frame.width = Some(143.75);
    stack.extras.tooltip = Some(payload.clone());
    stack.action = Some(Action::Send {
        to: Some(payload.clone()),
        msg: Data::Map(
            [(
                payload.clone(),
                Data::List(vec![Data::String(payload.clone()), Data::Bool(false)]),
            )]
            .into(),
        ),
    });
    stack.children.push(Node::Problem(payload.clone()));
    stack.children.push(Node::Text(Text::plain(payload)));
    assert_count(&tree);
}

#[test]
fn exact_debug_byte_limit_is_inclusive() {
    use crate::{Node, Text};
    let overhead = format!("{:?}", Node::Text(Text::plain(String::new()))).len();
    let mut tree = Node::Text(Text::plain("x".repeat(MAX_BYTES - overhead)));
    assert_eq!(check_view_budget(&tree), Ok(()));
    let Node::Text(text) = &mut tree else {
        panic!("text")
    };
    text.text.push('x');
    assert_eq!(check_view_budget(&tree), Err(crate::CaptureError::Limit));
}
