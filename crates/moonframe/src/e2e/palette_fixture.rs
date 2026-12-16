//! Shared disposable palette project and private host preview checks.
use {
    moonframe_core::{Data, Node, SHELL, Workspace},
    std::{fs, path::Path},
    tempfile::TempDir,
};

const PARENT: &str = include_str!("../../../../scripts/explorer/authoring/palette/parent.luau");
pub(crate) const CHILD: &str = "shell/command-palette#demo";
pub(crate) const FILE: &str = "components/command-palette.luau";
pub(crate) const NAME: &str = "command-palette";

pub(crate) fn project(source: &str) -> TempDir {
    let stage = tempfile::tempdir().unwrap();
    let root = stage.path();
    fs::write(root.join("main.luau"), PARENT).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join(FILE), source).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    for file in [
        "style.luau",
        "components/kbd.luau",
        "components/key-hints.luau",
    ] {
        fs::copy(app.join(file), root.join(file)).unwrap();
    }
    // Start the native watchers on a directory without pending setup writes.
    let dir = tempfile::tempdir().unwrap();
    fs::rename(root, dir.path()).unwrap();
    dir
}

pub(crate) fn flip(ws: &mut Workspace) {
    ws.send(SHELL, SHELL, Data::from("flip"));
}

pub(crate) fn check_candidate(node: &Node, query: &str, reason: &str) {
    let mut field = false;
    let mut disabled = false;
    let mut label = false;
    fn visit(node: &Node, check: &mut impl FnMut(&Node)) {
        check(node);
        match node {
            Node::Overlay(layer) => visit(&layer.content, check),
            Node::Stack(stack) => stack.children.iter().for_each(|child| visit(child, check)),
            _ => {},
        }
    }
    visit(node, &mut |entry| match entry {
        Node::Input(input) if input.id.as_deref() == Some("query") => {
            field = true;
            assert_eq!(input.value.as_deref(), Some(query));
            assert!(input.focus);
            assert_eq!(
                input.submit.as_ref().unwrap().get("id"),
                Some(&Data::from("b"))
            );
        },
        Node::Stack(row)
            if entry
                .semantic_action()
                .is_some_and(|a| a.action == "demo.choose" && a.id == "b") =>
        {
            disabled = true;
            assert!(!row.extras.declaration.as_ref().unwrap().enabled);
            assert!(row.action.is_none());
            visit(entry, &mut |part| {
                if matches!(part, Node::Text(text) if text.text == reason) {
                    label = true;
                }
            });
        },
        _ => {},
    });
    assert!(
        field && disabled && label,
        "candidate must retain the query and disabled B with {reason}"
    );
}
