//! Compare the inert property preview with the actual generated component.
//! Keep both on the same checked tree, with the same data, width and theme.
use {
    crate::project,
    moonframe_core::{
        ActionPermission, ActionScope, Data, Input, Node, SHELL, SemanticAction, Workspace,
    },
};

fn valid(ws: &Workspace) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

fn click(ws: &mut Workspace, name: &str, id: &str) {
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Operate,
    };
    let actions = ws.view_actions(SHELL, scope).unwrap();
    let target = SemanticAction {
        action: format!("studio.{name}"),
        id: id.into(),
    };
    ws.invoke_action(SHELL, scope, &target, &actions.revision)
        .unwrap_or_else(|e| panic!("{target:?}: {e:?}"));
    valid(ws);
}

pub(crate) fn elements(ws: &Workspace) -> Vec<&Node> {
    fn visit<'a>(node: &'a Node, nodes: &mut Vec<&'a Node>) {
        nodes.push(node);
        if let Node::Stack(stack) = node {
            for child in &stack.children {
                visit(child, nodes);
            }
        }
    }
    let mut nodes = Vec::new();
    visit(ws.shell().view().unwrap(), &mut nodes);
    nodes
}

pub(crate) fn options(ws: &Workspace, action: &str) -> Vec<String> {
    let ids: Vec<_> = elements(ws)
        .into_iter()
        .filter_map(Node::semantic_action)
        .filter(|target| target.action == action)
        .map(|target| target.id.clone())
        .collect();
    assert!(!ids.is_empty(), "No controls for {action}");
    ids
}

// Source locations differ between the generated file and playground.luau.
// Preserve everything else, including the order of children and every style.
fn strip_lines(node: &mut Node) {
    match node {
        Node::Stack(stack) => {
            assert!(stack.action.is_none() && stack.pointer.is_none());
            if stack.key.as_deref() == Some("studio-label") {
                stack.key = None;
            }
            stack.look.line = None;
            for child in &mut stack.children {
                strip_lines(child);
            }
        },
        Node::Text(text) => text.look.line = None,
        Node::Icon(icon) => icon.look.line = None,
        _ => panic!("Unexpected element in an inert sample: {node:?}"),
    }
}

pub(crate) fn sample(ws: &Workspace, key: &str) -> Node {
    let mut node = elements(ws)
        .into_iter()
        .find(|node| matches!(node, Node::Stack(stack) if stack.key.as_deref() == Some(key)))
        .unwrap_or_else(|| panic!("Missing {key} sample"))
        .clone();
    if let Node::Stack(stack) = &mut node {
        stack.key = None;
    }
    strip_lines(&mut node);
    node
}

fn filter(ws: &Workspace) -> &Input {
    elements(ws)
        .into_iter()
        .find_map(|node| match node {
            Node::Input(input) if input.id.as_deref() == Some("filter") => Some(input),
            _ => None,
        })
        .unwrap()
}

fn send(ws: &mut Workspace, msg: Data) {
    ws.send(SHELL, SHELL, msg);
    valid(ws);
}

fn query(ws: &mut Workspace, value: &str) {
    let msg = Input::message(filter(ws).change.as_ref().unwrap(), value);
    send(ws, msg);
}

#[test]
fn filter_searches_closed_folders_and_keyboard_selection_preserves_expansion() {
    let dir = project::stage().unwrap();
    let mut ws = Workspace::open(dir.path(), true);
    valid(&ws);
    let visible = |ws: &Workspace, id: &str| options(ws, "studio.select").iter().any(|s| s == id);
    assert!(!visible(&ws, "docs/notes.txt"));
    click(&mut ws, "find", "files");
    assert!(filter(&ws).focus);
    query(&mut ws, "NoTeS");
    assert!(visible(&ws, "docs/notes.txt") && !visible(&ws, "main.rs"));
    let down = filter(&ws)
        .keys
        .iter()
        .find(|(key, _)| key.key == "down")
        .unwrap()
        .1
        .clone();
    send(&mut ws, down);
    let choose = filter(&ws).submit.clone().unwrap();
    send(&mut ws, choose);
    assert_eq!(
        ws.shell().state().unwrap().unwrap().get("id"),
        Some(&Data::from("docs/notes.txt"))
    );
    query(&mut ws, "");
    assert!(!visible(&ws, "docs/notes.txt"));
    for folder in ["docs", "tests", "src", "src/map"] {
        click(&mut ws, "folder", folder);
    }
    for file in ["docs/notes.txt", "tests/smoke.rs", "src/map/tile.rs"] {
        assert!(visible(&ws, file));
    }
    click(&mut ws, "folder", "src");
    assert!(!visible(&ws, "src/map/tile.rs"));
    click(&mut ws, "folder", "src");
    assert!(visible(&ws, "src/map/tile.rs"));
    click(&mut ws, "app", "inbox");
    query(&mut ws, "mIrA");
    assert!(visible(&ws, "design") && !visible(&ws, "release"));
    assert!(ws.take_outbox().is_empty());
}

#[test]
fn live_inspector_agrees_with_public_width_decision() {
    let dir = project::stage().unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    valid(&ws);
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Operate,
    };
    for (app, id, detail) in [("files", "main.rs", "12 KB"), ("inbox", "design", "10:42")] {
        if app == "inbox" {
            click(&mut ws, "app", app);
        }
        click(&mut ws, "select", id);
        let target = SemanticAction {
            action: "studio.select".into(),
            id: id.into(),
        };
        for (width, visible, badge) in [(239, false, "239 < 240 pt"), (240, true, "240 ≥ 240 pt")]
        {
            click(&mut ws, "width", &width.to_string());
            let revision = ws.view_actions(SHELL, scope).unwrap().revision;
            let report = ws
                .explain_action(SHELL, scope, &target, &revision, None)
                .unwrap();
            let layout = report.get("declared").unwrap().get("layout").unwrap();
            assert_eq!(layout.get("width"), Some(&Data::Integer(width)));
            assert_eq!(layout.get("minimum"), Some(&Data::Integer(240)));
            assert_eq!(layout.get("shown"), Some(&Data::Bool(visible)));
            let nodes = elements(&ws);
            assert!(
                nodes
                    .iter()
                    .any(|n| matches!(n, Node::Badge(b) if b.text == badge))
            );
            let result = if visible {
                "inline"
            } else {
                "hidden"
            };
            let suffix = format!("({detail}) is {result}");
            assert!(
                nodes
                    .iter()
                    .any(|n| matches!(n, Node::Text(t) if t.text.ends_with(&suffix)))
            );
        }
    }
}
