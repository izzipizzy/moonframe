//! The shipped sidebar, a measured base and two independent mount widths.
//! The only edited bytes belong to a component in a disposable project.
use {
    crate::{
        source_files::commit_reviewed,
        window_agent::{
            WindowAgent,
            proposal::module::{ComponentJob, LocalPreview, LocalReview},
        },
    },
    moonframe_core::{
        Action, CaptureError, CaptureGrant, Data, Extras, Input, Node, SHELL, Scroll, Stack,
        Workspace,
    },
    serde_json::json,
    std::{fs, path::Path, sync::Arc, thread, time::Duration},
};

const NAME: &str = "conversation-list";
const FILE: &str = "components/conversation-list.luau";
const BASE: &str = "sidebar";
const PICK: &str = "sidebar#narrow";
const EDGE: &str = "sidebar#boundary";
const ORIGINAL: &str = include_str!("../../../../../../../app/components/conversation-list.luau");

fn grant(owner: &'static str) -> CaptureGrant<'static> {
    CaptureGrant {
        owner,
        inputs: &["relay"],
    }
}

fn publish(ws: &mut Workspace, selected: &str, search: &str) {
    let conversations = [
        ("private-a", "Example", "9:41"),
        ("private-b", "Bea", "9:42"),
    ]
    .map(|(id, name, time)| {
        Data::map([
            ("id", id.into()),
            ("name", name.into()),
            ("time", time.into()),
        ])
    });
    ws.set_host(
        "relay",
        Data::map([
            ("conversations", Data::List(conversations.into())),
            ("selected", selected.into()),
            ("search", search.into()),
            ("filter", "all".into()),
        ]),
    );
}

fn measure(ws: &mut Workspace, width: i64) {
    ws.send(
        BASE,
        BASE,
        Data::map([("pane", true.into()), ("width", width.into())]),
    );
}

fn project() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::create_dir_all(root.join("mods/sidebar")).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod {view=function()
        return ui.row {
            ui.mount "sidebar",
            ui.mount {"sidebar",id="narrow",props={paneWidth=260}},
            ui.mount {"sidebar",id="boundary",props={paneWidth=280}},
        }
    end}"#,
    )
    .unwrap();
    fs::copy(
        repo.join("examples/relay/mods/sidebar/main.luau"),
        root.join("mods/sidebar/main.luau"),
    )
    .unwrap();
    for name in [
        NAME,
        "avatar",
        "count-bubble",
        "pill-tabs",
        "search-field",
        "kbd",
    ] {
        let file = format!("components/{name}.luau");
        fs::copy(repo.join("app").join(&file), root.join(file)).unwrap();
    }
    let mut ws = Workspace::open_for_window(
        root.as_path(),
        false,
        None,
        [("messaging".into(), true)].into(),
    );
    publish(&mut ws, "private-a", "");
    measure(&mut ws, 320);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn prepare(ws: &Workspace, before: &str, after: &str) -> (LocalReview, ComponentJob) {
    let revision = ws.component_revision(PICK, grant(PICK)).unwrap();
    let draws = ws
        .component_consumers(NAME, PICK, &revision, &[BASE, EDGE, PICK].map(grant))
        .unwrap();
    // The host chooses the review order, independently of discovery order.
    let evidence = [PICK, EDGE, BASE].map(|owner| {
        let (grant, revision) = draws.iter().find(|(g, _)| g.owner == owner).unwrap();
        (
            ws.capture_component(owner, revision, *grant).unwrap(),
            *grant,
        )
    });
    LocalReview::prepare(ws, NAME, before.into(), after.into(), evidence.into()).unwrap()
}

fn nodes(root: &Node) -> Vec<&Node> {
    let mut result = Vec::new();
    let mut todo = vec![root];
    while let Some(node) = todo.pop() {
        result.push(node);
        if let Node::Stack(s) = node {
            todo.extend(s.children.iter().rev());
        }
    }
    result
}

fn rows(root: &Node) -> Vec<&Stack> {
    nodes(root)
        .into_iter()
        .filter_map(|n| match n {
            Node::Stack(s) if n.has_public_layout() => Some(s),
            _ => None,
        })
        .collect()
}

fn text_parent<'a>(node: &'a Node, value: &str) -> &'a Stack {
    nodes(node)
        .into_iter()
        .find_map(|n| {
            let Node::Stack(stack) = n else {
                return None;
            };
            stack
                .children
                .iter()
                .any(|child| matches!(child, Node::Text(t) if t.text == value))
                .then_some(stack)
        })
        .unwrap()
}

fn assert_layout(root: &Node, width: i64, minimum: i64, changed: bool) {
    let expected = if changed {
        vec![("Bea", "9:42", true)]
    } else {
        vec![("Example", "9:41", true), ("Bea", "9:42", false)]
    };
    let timed: Vec<_> = nodes(root)
        .into_iter()
        .filter(|n| n.has_public_layout())
        .collect();
    assert_eq!(timed.len(), expected.len());
    for (node, (name, time, selected)) in timed.into_iter().zip(expected) {
        let Node::Stack(row) = node else {
            panic!()
        };
        assert_eq!(row.selected, selected);
        let decision = node.public_layout().unwrap();
        assert_eq!(decision.get("width"), Some(&width.into()));
        assert_eq!(decision.get("minimum"), Some(&minimum.into()));
        assert_eq!(decision.get("shown"), Some(&(width >= minimum).into()));
        // Inspect the actual children independently of the declaration.
        let line = text_parent(node, name);
        let container = text_parent(node, time);
        if width >= minimum {
            assert!(std::ptr::eq(line, container));
        } else {
            assert!(container.children.windows(2).any(|pair| {
                matches!(&pair[0], Node::Stack(first) if std::ptr::eq(first, line))
                    && matches!(&pair[1], Node::Text(t) if t.text == time)
            }));
        }
    }
}

fn assert_inert(root: &Node) {
    for node in nodes(root) {
        let extras = match node {
            Node::Stack(s) => {
                assert!(s.measure.is_none() && s.outside.is_none() && s.action.is_none());
                assert!(s.ends.is_none() && s.pointer.is_none() && !s.drag);
                assert!(s.key.is_none() && s.scroll_to.is_none() && s.frame.scroll == Scroll::No);
                assert_eq!(s.keys, Default::default());
                &s.extras
            },
            Node::Button(b) => {
                assert!(b.action.is_none() && b.declaration.is_none() && b.disabled);
                &b.extras
            },
            Node::Badge(b) => &b.extras,
            Node::Text(t) => &t.extras,
            Node::Icon(i) if !i.spin => &i.extras,
            Node::Divider | Node::Spacer => continue,
            _ => panic!("unexpected active node"),
        };
        assert_eq!(*extras, Extras {
            layout: extras.layout.clone(),
            ..Default::default()
        });
    }
    assert!(!format!("{root:?}").contains("private-"));
}

fn review(ws: &Workspace, before: &str, after: &str, undo: bool, changed: bool) -> LocalPreview {
    let (local, job) = prepare(ws, before, after);
    let (from, to) = if undo {
        (280, 0)
    } else {
        (0, 280)
    };
    let checked = thread::spawn(move || {
        job.run_inert(|index, old, new| {
            let width = [260, 280, 320][index];
            assert_layout(&old, width, from, changed);
            assert_layout(new, width, to, changed);
            for (a, b) in rows(&old).into_iter().zip(rows(new)) {
                assert!(matches!(a.action, Some(Action::Send { .. })));
                assert_eq!(a.action, b.action);
                assert!(b.extras.semantic.is_none());
            }
            Ok(())
        })
    })
    .join()
    .unwrap()
    .unwrap();
    let result = local.finish(ws, checked).unwrap();
    for (index, width) in [260, 280, 320].into_iter().enumerate() {
        let tree = result.inert_view(index).unwrap();
        assert_inert(tree);
        assert_layout(tree, width, to, changed);
    }
    assert!(!ws.has_outgoing());
    result
}

fn commit(ws: &mut Workspace, root: &Path, mut preview: LocalPreview, after: &str) {
    let mut isolated = preview.take_inert_workspace(ws, 0).unwrap();
    assert!(preview.inert_view(0).is_none());
    assert_eq!(
        preview.take_inert_workspace(ws, 0).err(),
        Some(CaptureError::Missing)
    );
    // A window may reconcile its package registry immediately on launch.
    isolated.set_roots(ws.roots().clone());
    isolated.reload();
    assert_eq!(isolated.stylesheet(), ws.stylesheet());
    assert!(isolated.shell().error().is_none());
    assert_eq!(isolated.roots().layers().next(), None);
    assert!(isolated.shell().keys().is_none() && isolated.shell().state().is_none());
    assert!(isolated.slot(PICK).is_none());
    isolated.set_host("relay", Data::Nil);
    isolated.send(SHELL, SHELL, "clear-search".into());
    assert!(!isolated.has_outgoing());
    assert_eq!(isolated.views_run(), 0);
    let tree = isolated.shell().view().unwrap();
    assert_inert(tree);
    let restored = after == ORIGINAL;
    assert_layout(
        tree,
        260,
        if restored {
            0
        } else {
            280
        },
        restored,
    );
    let current = fs::read_to_string(root.join(FILE)).unwrap();
    let patch = preview.approve(ws, &current).unwrap();
    let write = commit_reviewed(
        root.canonicalize().unwrap(),
        "component:conversation-list",
        patch,
        || {},
    )
    .unwrap();
    assert_eq!(write.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(()));
    assert_eq!(fs::read_to_string(root.join(FILE)).unwrap(), after);
    ws.reload();
    assert!(ws.problems().is_empty());
    for (owner, width) in [(PICK, 260), (EDGE, 280), (BASE, 320)] {
        assert_layout(
            ws.slot(owner).unwrap().view().unwrap(),
            width,
            if restored {
                0
            } else {
                280
            },
            restored,
        );
    }
}

// Drive the real private handlers. Check the outgoing requests before
// publishing the corresponding synthetic provider inputs.
fn change_work(ws: &mut Workspace) {
    let live = ws.slot(PICK).unwrap().view().unwrap();
    let search = nodes(live)
        .into_iter()
        .find_map(|node| match node {
            Node::Input(input) => input.change.as_ref(),
            _ => None,
        })
        .unwrap();
    ws.send(PICK, PICK, Input::message(search, "be"));
    assert_eq!(ws.take_outbox(), vec![(
        "relay".into(),
        PICK.into(),
        Data::map([("cmd", "set_search".into()), ("query", "be".into())]),
    )]);
    publish(ws, "private-a", "be");
    let live = ws.slot(PICK).unwrap().view().unwrap();
    let action = rows(live)[0].action.clone().unwrap();
    ws.dispatch(PICK, &action);
    assert_eq!(ws.take_outbox(), vec![(
        "relay".into(),
        PICK.into(),
        Data::map([("cmd", "select_chat".into()), ("id", "private-b".into())]),
    )]);
    publish(ws, "private-b", "be");
}

#[test]
fn checked_sidebar_rejects_stale_peer_and_undo_keeps_current_work() {
    let (dir, mut ws) = project();
    let site = "local TIME_BELOW_MINIMUM = 0";
    assert_eq!(ORIGINAL.matches(site).count(), 1);
    let after = ORIGINAL.replace(site, "local TIME_BELOW_MINIMUM = 280");
    let revision = ws.component_revision(PICK, grant(PICK)).unwrap();
    assert_eq!(
        ws.component_consumers(NAME, PICK, &revision, &[PICK, EDGE].map(grant))
            .err(),
        Some(CaptureError::Denied)
    );
    let mut preview = review(&ws, ORIGINAL, &after, false, false);
    let (local, job) = prepare(&ws, ORIGINAL, &after);
    let checked = thread::spawn(move || job.run_inert(|_, _, _| Ok(())))
        .join()
        .unwrap()
        .unwrap();
    measure(&mut ws, 310);
    assert_eq!(ws.component_revision(PICK, grant(PICK)).unwrap(), revision);
    assert_eq!(local.finish(&ws, checked).err(), Some(CaptureError::Stale));
    assert_eq!(
        preview.take_inert_workspace(&ws, 0).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(
        preview.approve(&ws, ORIGINAL).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), ORIGINAL);
    measure(&mut ws, 320);
    let apply = review(&ws, ORIGINAL, &after, false, false);
    commit(&mut ws, dir.path(), apply, &after);
    let stale = review(&ws, &after, ORIGINAL, true, false);
    change_work(&mut ws);
    assert_eq!(stale.approve(&ws, &after).err(), Some(CaptureError::Stale));
    let undo = review(&ws, &after, ORIGINAL, true, true);
    assert!(
        nodes(undo.inert_view(0).unwrap())
            .iter()
            .any(|n| matches!(n,Node::Text(t) if t.text == "be"))
    );
    commit(&mut ws, dir.path(), undo, ORIGINAL);
    let live = ws.slot(PICK).unwrap().view().unwrap();
    assert!(
        nodes(live)
            .iter()
            .any(|n| matches!(n,Node::Input(i) if i.value.as_deref() == Some("be")))
    );
    assert!(
        matches!(&rows(live)[0].action, Some(Action::Send { msg, .. }) if msg.get("select") == Some(&"private-b".into()))
    );
    println!(
        "relay_preview widths=260,280,320 peer_stale=finish,display,approve apply=below,inline,inline undo_stale=rejected undo=inline,inline,inline search=kept selection=kept source=restored"
    );
}

#[test]
fn capture_client_cannot_request_private_preview_or_approval() {
    let (_dir, mut ws) = project();
    let (mut agent, client) = WindowAgent::new(grant(PICK));
    agent.install(&mut ws, Arc::new(|| {}));
    ws.finish_capture_pick(|_| Some(PICK.into()));
    for method in ["status", "preview", "approve", "undo", "inert_view"] {
        let answer = client.submit(json!({"method":method})).unwrap();
        agent.drain(&ws);
        let result = answer.try_recv().unwrap();
        if method == "status" {
            assert_eq!(result["state"], "ready")
        } else {
            assert!(result.get("error").is_some())
        }
        for secret in [
            "private-",
            "Example",
            "Bea",
            PICK,
            FILE,
            "TIME_BELOW_MINIMUM",
            "main.luau",
        ] {
            assert!(!result.to_string().contains(secret));
        }
    }
}

mod offer;
