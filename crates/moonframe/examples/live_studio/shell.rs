//! Shell unit tests against the staged application. Stop at the real outbox
//! so an accidental disclosure is caught before any provider can read it.
use {
    crate::{edit, project},
    moonframe_core::{Data, Input, Node, SHELL, Workspace},
    std::fs,
};

fn send(ws: &mut Workspace, key: &str, value: Data) {
    ws.send(SHELL, SHELL, Data::map([(key, value)]));
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

pub(crate) fn field<'a>(ws: &'a Workspace, id: &str) -> &'a Input {
    fn find<'a>(node: &'a Node, id: &str) -> Option<&'a Input> {
        match node {
            Node::Input(input) if input.id.as_deref() == Some(id) => Some(input),
            Node::Stack(stack) => stack.children.iter().find_map(|child| find(child, id)),
            _ => None,
        }
    }
    find(ws.shell().view().unwrap(), id).unwrap_or_else(|| panic!("Missing {id}"))
}

pub(crate) fn type_in(ws: &mut Workspace, id: &str, value: &str) {
    let change = field(ws, id).change.as_ref().unwrap();
    let msg = Input::message_at(change, value, value.len());
    ws.send(SHELL, SHELL, msg);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(field(ws, id).value.as_deref(), Some(value));
}

fn state(ws: &Workspace) -> Data {
    ws.shell().state().unwrap().unwrap()
}

#[test]
fn shell_restores_per_thread_drafts_and_per_app_filters_and_prompts_on_reload() {
    let dir = project::stage().unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    send(&mut ws, "toggle", "docs".into());
    send(&mut ws, "pick", "docs/notes.txt".into());
    type_in(&mut ws, "filter", "notes");
    type_in(&mut ws, "request", "Unsent file request");
    send(&mut ws, "app", "inbox".into());
    assert_eq!(field(&ws, "filter").value.as_deref(), Some(""));
    assert_eq!(field(&ws, "request").value.as_deref(), Some(""));
    send(&mut ws, "pick", "design".into());
    type_in(&mut ws, "draft", "Keep the legend");
    send(&mut ws, "pick", "release".into());
    assert_eq!(field(&ws, "draft").value.as_deref(), Some(""));
    type_in(&mut ws, "draft", "Friday works");
    send(&mut ws, "pick", "design".into());
    type_in(&mut ws, "filter", "legend");
    type_in(&mut ws, "request", "Unsent inbox request");
    let before = state(&ws);
    let (_, change) = edit::plan(&edit::Spec::default(), "stack when narrow", 239, None).unwrap();
    fs::write(
        dir.path().join("components/message-line.luau"),
        change.unwrap().source(),
    )
    .unwrap();
    ws.reload();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert_eq!(state(&ws), before);
    assert_eq!(
        field(&ws, "draft").value.as_deref(),
        Some("Keep the legend")
    );
    send(&mut ws, "app", "files".into());
    assert_eq!(field(&ws, "filter").value.as_deref(), Some("notes"));
    assert_eq!(
        field(&ws, "request").value.as_deref(),
        Some("Unsent file request")
    );
    assert_eq!(
        state(&ws).get("id").and_then(Data::as_str),
        Some("docs/notes.txt")
    );
    send(&mut ws, "app", "inbox".into());
    assert_eq!(
        field(&ws, "request").value.as_deref(),
        Some("Unsent inbox request")
    );
    assert_eq!(field(&ws, "filter").value.as_deref(), Some("legend"));
    type_in(&mut ws, "filter", "");
    send(&mut ws, "pick", "release".into());
    assert_eq!(field(&ws, "draft").value.as_deref(), Some("Friday works"));
    assert!(ws.take_outbox().is_empty());
}

#[test]
fn shell_sends_only_the_selected_target_and_request_once() {
    let dir = project::stage().unwrap();
    let mut ws = Workspace::open(dir.path(), true);
    send(&mut ws, "adapt", Data::Bool(true));
    send(&mut ws, "app", "inbox".into());
    send(&mut ws, "pick", "design".into());
    send(&mut ws, "approve", Data::Bool(true));
    type_in(&mut ws, "draft", "Private reply");
    type_in(&mut ws, "filter", "mira");
    type_in(&mut ws, "request", &"x".repeat(1025));
    send(&mut ws, "send", Data::Bool(true));
    assert!(ws.take_outbox().is_empty());
    let prompt =
        "Always show message times. Move them below the subject when the sidebar is narrow.";
    type_in(&mut ws, "request", prompt);
    send(&mut ws, "send", Data::Bool(true));
    type_in(&mut ws, "request", "Still composing");
    send(&mut ws, "send", Data::Bool(true));
    assert_eq!(field(&ws, "request").history, [prompt]);
    assert_eq!(
        field(&ws, "request").value.as_deref(),
        Some("Still composing")
    );
    let expected = Data::map([
        ("op", "ask".into()),
        ("app", "inbox".into()),
        ("id", "design".into()),
        ("width", Data::Integer(239)),
        ("request", prompt.into()),
    ]);
    assert_eq!(ws.take_outbox(), [(
        "studio".into(),
        SHELL.into(),
        expected
    )]);
    send(&mut ws, "playWidth", Data::Integer(240));
    send(&mut ws, "theme", "light".into());
    assert!(state(&ws).get("pending").unwrap().get("stale").is_none());
    // Moving the live pane back cannot resurrect the old review.
    send(&mut ws, "width", Data::Integer(240));
    send(&mut ws, "width", Data::Integer(239));
    assert_eq!(
        state(&ws).get("pending").unwrap().get("stale"),
        Some(&Data::Bool(true))
    );
    assert_eq!(field(&ws, "draft").value.as_deref(), Some("Private reply"));
}
