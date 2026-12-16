//! The same driver as the native tests, plus a separate two-consumer race.
#![cfg(any(target_os = "macos", target_os = "linux"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "palette_review/independent.rs"]
mod independent;

#[path = "../../moonframe/src/e2e/palette_review.rs"]
mod palette_review;

use {
    moonframe_core::{CaptureError, CaptureGrant, Data, Input, Node, SHELL, TextOf, Workspace},
    moonframe_providers::window_agent::proposal::module::ComponentReview,
    palette_review::{Change, Trial, flip, project, publish},
    std::{fs, path::Path},
};

const CHILD: &str = "shell/command-palette#demo";
const PEER: &str = "shell/command-palette#peer";

fn open(path: &Path) -> Workspace {
    let ws = Workspace::open_for_window(path, false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws
}

fn field(ws: &Workspace, owner: &str, key: &str) -> Data {
    fn find(node: &Node) -> Option<&Input> {
        match node {
            Node::Input(input) if input.id.as_deref() == Some("query") => Some(input),
            Node::Overlay(layer) => find(&layer.content),
            Node::Stack(stack) => stack.children.iter().find_map(find),
            _ => None,
        }
    }
    let input = find(ws.slot(owner).unwrap().view().unwrap()).unwrap();
    let value = input.value.as_deref().unwrap();
    match key {
        "down" => {
            let (_, msg) = input
                .keys
                .iter()
                .find(|(key, _)| key.key == "down")
                .unwrap();
            Input::message(msg, value)
        },
        "enter" => Input::message(input.submit.as_ref().unwrap(), value),
        text => Input::message(input.change.as_ref().unwrap(), text),
    }
}

fn state(ws: &Workspace, owner: &str) -> Data {
    ws.slot(owner).unwrap().state().unwrap().unwrap()
}

fn cursor(ws: &Workspace, query: &str, index: i64, id: &str) {
    let state = state(ws, CHILD);
    assert_eq!(state.get("query"), Some(&Data::from(query)));
    assert_eq!(state.get("highlighted"), Some(&Data::Integer(index)));
    assert_eq!(state.get("cursor"), Some(&Data::from(id)));
    assert_eq!(field(ws, CHILD, "enter").get("id"), Some(&Data::from(id)));
}

#[test]
fn reviewed_disk_apply_and_fresh_undo_preserve_current_input() {
    for trial in [Trial::ordinary(), Trial::declarative()] {
        let dir = project(&trial.starter);
        let mut ws = open(dir.path());
        let text = |ws: &Workspace| ws.drawn_text(&TextOf::Mod(CHILD.into())).unwrap();
        for key in ["run", "down", "enter"] {
            ws.send(CHILD, CHILD, field(&ws, CHILD, key));
        }
        cursor(&ws, "run", 2, "b");
        publish(dir.path(), &ws, &trial, Change::Apply);
        ws.reload();
        assert!(text(&ws).contains("Local · Unavailable: Save first"));
        cursor(&ws, "run", 2, "b");
        flip(&mut ws);
        cursor(&ws, "run", 2, "b");
        ws.send(CHILD, CHILD, field(&ws, CHILD, "ru"));
        cursor(&ws, "ru", 1, "b");
        assert!(text(&ws).contains("Local · Unavailable: Needs sync"));
        publish(dir.path(), &ws, &trial, Change::Undo);
        ws.reload();
        assert!(text(&ws).contains("Needs sync"));
        assert!(!text(&ws).contains("Unavailable:"));
        cursor(&ws, "ru", 1, "b");
        ws.send(CHILD, CHILD, field(&ws, CHILD, "enter"));
        assert_eq!(state(&ws, SHELL).get("count"), Some(&Data::Integer(0)));
        ws.send(CHILD, CHILD, field(&ws, CHILD, "down"));
        cursor(&ws, "ru", 2, "a");
        ws.send(CHILD, CHILD, field(&ws, CHILD, "enter"));
        let parent = state(&ws, SHELL);
        assert_eq!(
            parent.get("count"),
            Some(&Data::Integer(1)),
            "{}",
            trial.arm
        );
        assert_eq!(parent.get("last"), Some(&Data::from("a")));
        assert!(!ws.has_outgoing());
    }
}

#[test]
fn unchanged_pick_does_not_authorize_a_changed_peer_or_allow_preview_bypass() {
    let trial = Trial::ordinary();
    let dir = project(&trial.starter);
    let root = dir.path();
    fs::write(root.join("main.luau"), r#"
        local palette = use "command-palette"
        return mod { view = function()
            local function child(id)
                return palette {
                    id = id, open = true, look = "spotlight",
                    commands = { {id = "b", action = "demo.choose", label = "Run B", disabled = true, disabled_reason = id} },
                }
            end
            return ui.column { child("demo"), child("peer") }
        end }
    "#).unwrap();
    let mut ws = open(root);
    let grants = [SHELL, CHILD, PEER].map(|owner| CaptureGrant { owner, inputs: &[] });
    let picked = ws.component_revision(CHILD, grants[1]).unwrap();
    let consumers = ws
        .component_consumers("command-palette", CHILD, &picked, &grants)
        .unwrap();
    let captures: Vec<_> = consumers
        .into_iter()
        .map(|(grant, revision)| {
            (
                ws.capture_component(grant.owner, &revision, grant).unwrap(),
                grant,
            )
        })
        .collect();
    let evidence: Vec<_> = captures
        .iter()
        .map(|(draw, grant)| (draw, *grant))
        .collect();
    let review =
        || ComponentReview::new("command-palette", &trial.starter, &trial.candidate).unwrap();
    assert_eq!(
        review().approve(&ws, &evidence, &trial.starter).err(),
        Some(CaptureError::Unsupported)
    );
    let shell_only = evidence
        .iter()
        .copied()
        .filter(|(draw, _)| draw.owner() == SHELL)
        .collect::<Vec<_>>();
    assert_eq!(
        review().approve(&ws, &shell_only, &trial.starter).err(),
        Some(CaptureError::Denied)
    );
    assert_eq!(
        review().preview(&ws, &shell_only).err(),
        Some(CaptureError::Denied)
    );
    let preview = review().preview(&ws, &evidence).unwrap();
    assert_ne!(
        preview.view(PEER).unwrap(),
        ws.slot(PEER).unwrap().view().unwrap()
    );
    ws.send(PEER, PEER, field(&ws, PEER, "run"));
    assert_eq!(ws.component_revision(CHILD, grants[1]).unwrap(), picked);
    let path = root.join("components/command-palette.luau");
    let fresh = fs::read_to_string(&path).unwrap();
    assert_eq!(
        preview.approve(&ws, &fresh).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(fs::read_to_string(path).unwrap(), trial.starter);
}

#[test]
fn only_the_host_can_publish_after_the_client_disconnects() {
    review_session(true);
}

#[test]
fn connected_client_verifies_publication_and_load_without_renderer_claims() {
    review_session(false);
}

fn review_session(disconnect: bool) {
    use {moonframe_core::SemanticAction, std::sync::Arc};

    let dir = palette_review::production_project();
    let file = dir.path().join("components/command-palette.luau");
    let original = fs::read(&file).unwrap();
    let mut ws = open(dir.path());
    let mut host = palette_review::Host::new();
    for key in ["run", "down"] {
        ws.send(CHILD, CHILD, field(&ws, CHILD, key));
    }
    for undo in [false, true] {
        let before = fs::read(&file).unwrap();
        let (mut agent, client) = host.arm();
        agent.install(&mut ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(CHILD).unwrap();
        let target = SemanticAction {
            action: "demo.choose".into(),
            id: "b".into(),
        };
        ws.finish_capture_pick_with_action(|_| Some((CHILD.into(), Some((revision, target)))));
        let mut ask = move |ws: &mut Workspace, request| {
            let answer = client.submit(request).unwrap();
            assert!(!agent.drain_live(ws));
            answer.try_recv().unwrap()
        };
        host.propose(undo, |request| ask(&mut ws, request));
        let mut connected = (!disconnect).then_some(ask);
        assert_eq!(fs::read(&file).unwrap(), before);
        host.publish(dir.path(), &mut ws, undo, |host, ws| {
            if let Some(ask) = &mut connected {
                host.verify(undo, "queued", false, |request| ask(ws, request));
            }
        });
        assert_ne!(fs::read(&file).unwrap(), before);
        if let Some(ask) = &mut connected {
            host.verify(undo, "written", false, |request| ask(&mut ws, request));
        }
        ws.reload();
        if let Some(ask) = &mut connected {
            let _loaded = host.loaded(&ws);
            host.verify(undo, "loaded", false, |request| ask(&mut ws, request));
        }
        if !undo {
            flip(&mut ws);
            ws.send(CHILD, CHILD, field(&ws, CHILD, "ru"));
        }
        cursor(&ws, "ru", 1, "b");
    }
    assert_eq!(fs::read(&file).unwrap(), original);
}

#[test]
fn authorized_site_preserves_a_newer_job_count_across_fresh_undo() {
    use {
        palette_review::{Host, site},
        std::sync::Arc,
    };
    let root = site::project(site::SOURCE);
    let mut ws = open(root.path());
    let mut host = Host::job();
    for undo in [false, true] {
        let (mut agent, client) = host.arm();
        agent.install(&mut ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(site::OWNER).unwrap();
        ws.finish_capture_pick_with_action(|_| {
            Some((site::OWNER.into(), Some((revision, site::target()))))
        });
        let mut ask = |ws: &mut Workspace, input| {
            let result = client.submit(input).unwrap();
            assert!(!agent.drain_live(ws));
            result.try_recv().unwrap()
        };
        host.propose(undo, |input| ask(&mut ws, input));
        host.publish(root.path(), &mut ws, undo, |host, ws| {
            host.verify(undo, "queued", false, |r| ask(ws, r))
        });
        host.verify(undo, "written", false, |r| ask(&mut ws, r));
        ws.reload();
        let _loaded = host.loaded(&ws);
        host.verify(undo, "loaded", false, |r| ask(&mut ws, r));
        let text = ws.drawn_text(&TextOf::Mod(site::OWNER.into())).unwrap();
        assert!(text.contains(if undo {
            "Queue task"
        } else {
            "Schedule job"
        }));
        assert!(text.contains(if undo {
            "Pending 1"
        } else {
            "Pending 0"
        }));
        ws.send(
            site::OWNER,
            site::OWNER,
            Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
        );
    }
    assert_eq!(
        fs::read_to_string(root.path().join(site::FILE)).unwrap(),
        site::SOURCE
    );
}
