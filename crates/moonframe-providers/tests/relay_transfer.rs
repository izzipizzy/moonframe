//! Independent host adoption using the shipped Accordion demo unchanged.
#![cfg(any(target_os = "macos", target_os = "linux"))]
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{Action, CaptureError, CaptureGrant, Node, SHELL, Stack, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::proposal::module::{LocalPreview, LocalReview},
    },
    std::{fs, path::Path, thread, time::Duration},
};

const NAME: &str = "accordion";
const FILE: &str = "components/accordion.luau";
const SOURCE: &str = include_str!("../../../app/components/accordion.luau");
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: SHELL,
    inputs: &[],
};

fn project(root: &Path) -> Workspace {
    let components = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/components");
    fs::create_dir(root.join("components")).unwrap();
    fs::copy(
        components.join("demos/accordion.luau"),
        root.join("main.luau"),
    )
    .unwrap();
    for name in [NAME, "collapsible", "segmented"] {
        let file = format!("{name}.luau");
        fs::copy(components.join(&file), root.join("components").join(file)).unwrap();
    }
    let ws = Workspace::open(root, false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws
}

fn divider(stack: &Stack) -> bool {
    stack.look.class.iter().any(|c| c == "accordion-divider")
}

// Equality after normalizing only the authorized field also checks that
// the real messages, selection and visible content survive the edit.
fn normalize(node: &mut Node, from: f32, to: f32) -> usize {
    let Node::Stack(stack) = node else {
        return 0;
    };
    if divider(stack) {
        assert_eq!(stack.frame.height, Some(from));
        stack.frame.height = Some(to);
        return 1;
    }
    stack
        .children
        .iter_mut()
        .map(|child| normalize(child, from, to))
        .sum()
}

fn inspect(ws: &Workspace, height: f32, files: bool, inert: bool) {
    let mut pending = vec![ws.shell().view().unwrap()];
    let mut labels = vec![];
    let mut actions = 0;
    let mut dividers = 0;
    let mut spinning = false;
    while let Some(node) = pending.pop() {
        match node {
            Node::Stack(stack) => {
                if divider(stack) {
                    assert_eq!(stack.frame.height, Some(height));
                    dividers += 1;
                }
                actions += usize::from(stack.action.is_some());
                pending.extend(&stack.children);
            },
            Node::Text(text) => labels.push(text.text.as_str()),
            Node::Icon(icon) => spinning |= icon.spin,
            Node::Spacer => {},
            _ => panic!("unexpected Accordion content"),
        }
    }
    assert!(dividers > 0);
    assert!(labels.contains(&"deploy · preview"));
    assert_eq!(labels.contains(&"src/currency.rs  +40"), files);
    assert_eq!(actions == 0, inert);
    assert_eq!(spinning, !inert);
    assert_eq!(ws.shell().state().is_none(), inert);
    println!(
        "accordion height={height} checks=true files={files} inert={inert} actions={actions} spinning={spinning}"
    );
}

// Dispatch the private click already attached to the named control.
fn click(ws: &mut Workspace, label: &str) {
    let mut pending = vec![ws.shell().view().unwrap()];
    let mut messages = vec![];
    while let Some(node) = pending.pop() {
        if let Node::Stack(stack) = node {
            if let Some(Action::Send { to: None, msg }) = &stack.action
                && stack
                    .children
                    .iter()
                    .any(|n| matches!(n, Node::Text(t) if t.text == label))
            {
                messages.push(msg.clone());
            }
            pending.extend(&stack.children);
        }
    }
    assert_eq!(messages.len(), 1);
    ws.send(SHELL, SHELL, messages.remove(0));
    assert!(ws.problems().is_empty());
}

fn preview(
    ws: &Workspace,
    before: &str,
    after: &str,
    from: f32,
    to: f32,
    files: bool,
) -> LocalPreview {
    let revision = ws.component_revision(SHELL, GRANT).unwrap();
    let capture = ws.capture_component(SHELL, &revision, GRANT).unwrap();
    let draws = vec![(capture, GRANT)];
    let (pending, job) =
        LocalReview::prepare(ws, NAME, before.into(), after.into(), draws).unwrap();
    let checked = thread::spawn(move || {
        job.run_inert(|_, mut old, new| {
            assert!(normalize(&mut old, from, to) > 0);
            assert_eq!(&old, new);
            Ok(())
        })
    })
    .join()
    .unwrap()
    .unwrap();
    let mut review = pending.finish(ws, checked).unwrap();
    let isolated = review.take_inert_workspace(ws, 0).unwrap();
    inspect(&isolated, to, files, true);
    inspect(ws, from, files, false);
    review
}

fn approve(ws: &mut Workspace, root: &Path, review: LocalPreview, after: &str) {
    let current = fs::read_to_string(root.join(FILE)).unwrap();
    let patch = review.approve(ws, &current).unwrap();
    commit_reviewed(root.to_owned(), "component:accordion", patch, || {})
        .unwrap()
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read_to_string(root.join(FILE)).unwrap(), after);
    ws.reload();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

#[test]
fn thicker_dividers_then_fresh_undo_keeps_both_sections_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut ws = project(&root);
    let site = r#"class = "accordion-divider", height = 1"#;
    assert_eq!(SOURCE.matches(site).count(), 1);
    let edited = SOURCE.replace(site, r#"class = "accordion-divider", height = 3"#);
    let review = preview(&ws, SOURCE, &edited, 1., 3., false);
    approve(&mut ws, &root, review, &edited);
    inspect(&ws, 3., false, false);

    let stale = preview(&ws, &edited, SOURCE, 3., 1., false);
    click(&mut ws, "Many open");
    click(&mut ws, "Files changed");
    let work = ws.shell().state().unwrap().unwrap();
    assert_eq!(work.get("mode").unwrap().as_str(), Some("many"));
    let current = fs::read_to_string(root.join(FILE)).unwrap();
    assert_eq!(
        stale.approve(&ws, &current).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(current, edited);
    println!("accordion stale inverse refused");

    let undo = preview(&ws, &edited, SOURCE, 3., 1., true);
    approve(&mut ws, &root, undo, SOURCE);
    assert_eq!(ws.shell().state().unwrap().unwrap(), work);
    inspect(&ws, 1., true, false);
    println!("accordion source restored, latest state equal");
}
