//! Trusted example policy for the bundled Inbox. The selected row is state,
//! not the scope of the edit. The component owns the prefix for every draft.
use {
    crate::review_controller as controller,
    moonframe_core::{CaptureGrant, Data, Node},
    moonframe_providers::window_agent::WindowAgent,
    std::{fs, io, path::PathBuf},
    tempfile::TempDir,
};

pub const FILE: &str = "components/conversation-list.luau";
const SOURCE: &str = include_str!("../../../../app/components/conversation-list.luau");

pub fn project() -> io::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    fs::create_dir_all(dir.path().join("mods/inbox"))?;
    fs::create_dir(dir.path().join("components"))?;
    for (file, text) in [
        (
            "main.luau",
            include_str!("../../../moonframe-app/examples/window_agent/main.luau"),
        ),
        (
            "mods/inbox/main.luau",
            include_str!("../../../moonframe-app/examples/window_agent/mods/inbox/main.luau"),
        ),
        ("style.luau", include_str!("../../../../app/style.luau")),
        (
            "components/avatar.luau",
            include_str!("../../../../app/components/avatar.luau"),
        ),
        (
            "components/count-bubble.luau",
            include_str!("../../../../app/components/count-bubble.luau"),
        ),
        (FILE, SOURCE),
    ] {
        fs::write(dir.path().join(file), text)?;
    }
    Ok(dir)
}

// Normalize only the prefix of a draft. The controller compares every
// other byte of the rendered message and every other node for equality.
fn replace(node: &mut Node, from: &str, to: &str) -> usize {
    let children = match node {
        Node::List(list) => &mut list.rows,
        Node::Stack(stack) => &mut stack.children,
        Node::Text(text)
            if text
                .look
                .class
                .iter()
                .any(|class| class == "conversation-list-draft")
                && text.text.starts_with(from) =>
        {
            text.text.replace_range(..from.len(), to);
            return 1;
        },
        _ => return 0,
    };
    children
        .iter_mut()
        .map(|child| replace(child, from, to))
        .sum()
}

pub fn attach(root: PathBuf) -> (WindowAgent, controller::Console) {
    controller::attach(root, &controller::Policy {
        file: FILE,
        source: SOURCE,
        name: "conversation-list",
        from: "Draft: ",
        to: "Unsent draft: ",
        inputs: &[CaptureGrant {
            owner: "inbox",
            inputs: &[],
        }],
        greeting: "disposable Inbox | component-wide draft prefix | click a conversation, then enter preview",
        scope: "component-wide draft prefix | ",
        unavailable: "select a conversation or wait for reload",
        rejected: "show the draft row before preview",
        eligible: |ws| {
            let state = ws.slot("inbox")?.state()?.ok()?;
            state.get("selected").and_then(Data::as_str).map(|_| ())
        },
        transform: |index, old, from, to| index == 0 && replace(old, from, to) == 1,
    })
}
