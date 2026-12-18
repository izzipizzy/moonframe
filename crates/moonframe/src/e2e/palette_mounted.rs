// Host-only review. The empty state has no declared public action.
use {
    moonframe_core::{CaptureGrant, CapturePicker, ComponentCapture, Data, Node, SHELL, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed, window_agent::proposal::module::ComponentReview,
    },
    serde_json::json,
    std::{
        cell::RefCell,
        fs,
        path::Path,
        process::Command,
        rc::Rc,
        time::{Duration, Instant},
    },
    tempfile::TempDir,
};

const NAME: &str = "command-palette";
pub const FILE: &str = "components/command-palette.luau";
const OWNER: &str = "palette/command-palette#main";
const CHILD: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &["looks"],
};
const PARENT: CaptureGrant<'static> = CaptureGrant {
    owner: "palette",
    inputs: &["acp"],
};
const OLD: &str = "No matching commands";
const NEW: &str = "No commands found";
const SOURCE: &str = include_str!("../../../../app/components/command-palette.luau");

pub fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = dir.path();
    fs::create_dir_all(root.join("mods/palette")).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    for file in ["main.luau", "style.luau", "mods/palette/main.luau"] {
        fs::copy(repo.join("examples/cairn").join(file), root.join(file)).unwrap();
    }
    for part in [
        "command-palette",
        "icon-button",
        "kbd",
        "key-hints",
        "nav-buttons",
        "status-bar",
        "tabs",
        "title-bar",
    ] {
        let file = format!("components/{part}.luau");
        fs::copy(repo.join("app").join(&file), root.join(file)).unwrap();
    }
    assert_eq!(fs::read_to_string(root.join(FILE)).unwrap(), SOURCE);
    dir
}

pub fn start(ws: &mut Workspace) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.send(SHELL, "palette", "open".into());
    search(ws, Phase::Apply);
}

pub fn search(ws: &mut Workspace, phase: Phase) {
    ws.send(
        SHELL,
        OWNER,
        Data::map([("msg", "query".into()), ("value", phase.query().into())]),
    );
    check(ws, phase, phase.before());
}

fn check_tree(node: &Node, query: &str, label: &str) {
    fn count(node: &Node, test: &impl Fn(&Node) -> bool) -> usize {
        usize::from(test(node))
            + match node {
                Node::Overlay(layer) => count(&layer.content, test),
                Node::Stack(stack) => stack.children.iter().map(|n| count(n, test)).sum(),
                _ => 0,
            }
    }
    assert_eq!(
        count(
            node,
            &|n| matches!(n,Node::Input(i) if i.id.as_deref()==Some("query") && i.value.as_deref()==Some(query) && i.submit.is_none())
        ),
        1
    );
    assert_eq!(
        count(node, &|n| matches!(n,Node::Text(t) if t.text==label)),
        1
    );
}

pub fn check(ws: &Workspace, phase: Phase, label: &str) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let slot = ws.slot(OWNER).expect("mounted palette");
    assert_eq!(
        slot.state()
            .unwrap()
            .unwrap()
            .get("query")
            .and_then(Data::as_str),
        Some(phase.query())
    );
    check_tree(slot.view().unwrap(), phase.query(), label);
}

pub fn reopen(ws: &mut Workspace, phase: Phase) -> bool {
    // Cairn initializes its parent closed. Check the mounted query before reopening it.
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    assert_eq!(
        state.get("query").and_then(Data::as_str),
        Some(phase.query())
    );
    let closed = ws
        .slot("palette")
        .unwrap()
        .state()
        .unwrap()
        .unwrap()
        .get("open")
        == Some(&Data::from(false));
    if closed {
        ws.send(SHELL, "palette", "open".into());
    }
    check(ws, phase, phase.after());
    closed
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Refuse,
    Apply,
    Undo,
}

pub fn phases() -> Vec<Phase> {
    if std::env::var_os("MF_MOUNTED_REVIEW").is_some() {
        vec![Phase::Apply, Phase::Undo]
    } else {
        vec![Phase::Refuse, Phase::Apply, Phase::Undo]
    }
}

impl Phase {
    fn query(self) -> &'static str {
        if self == Self::Undo {
            "zzqx-more"
        } else {
            "zzqx"
        }
    }

    pub fn before(self) -> &'static str {
        if self == Self::Undo {
            NEW
        } else {
            OLD
        }
    }

    pub fn after(self) -> &'static str {
        if self == Self::Apply {
            NEW
        } else {
            OLD
        }
    }
}

pub fn arm(ws: &mut Workspace) -> impl FnOnce() -> ComponentCapture + use<> {
    let saved = Rc::new(RefCell::new(None));
    let result = saved.clone();
    ws.arm_capture(CapturePicker::new(CHILD, move |capture| {
        assert!(result.replace(Some(capture)).is_none());
    }));
    move || saved.take().expect("owner pick").unwrap()
}

fn authorize(root: &Path, renderer: &str, phase: Phase, revision: &str) -> bool {
    let Some(directory) = std::env::var_os("MF_MOUNTED_REVIEW") else {
        return phase != Phase::Refuse;
    };
    let gate = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/explorer/mounted-review/review.py");
    let output = Command::new("python3")
        .arg("-B")
        .arg(gate)
        .arg("decide")
        .arg(directory)
        .arg(root)
        .arg(renderer)
        .arg(if phase == Phase::Undo {
            "restore"
        } else {
            "apply"
        })
        .arg(revision)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    match output.stdout.as_slice() {
        b"approve\n" => true,
        b"refuse\n" if phase == Phase::Apply => false,
        _ => panic!("missing decision"),
    }
}

pub fn review(
    w: &mut impl ReviewWindow,
    root: &Path,
    renderer: &str,
    phase: Phase,
    picked: ComponentCapture,
) -> bool {
    let start = Instant::now();
    assert!(picked.is_component_instance() && picked.picked_action().is_none());
    assert_eq!(picked.owner(), OWNER);
    let literal = format!("\"{OLD}\"");
    assert_eq!(SOURCE.matches(&literal).count(), 1);
    let updated = SOURCE.replace(&literal, &format!("\"{NEW}\""));
    let (before, after) = if phase == Phase::Undo {
        (updated.as_str(), SOURCE)
    } else {
        (SOURCE, updated.as_str())
    };
    let parent = w.read_review(|ws| {
        check(ws, phase, phase.before());
        let revision = ws.component_revision("palette", PARENT).unwrap();
        ws.capture_component("palette", &revision, PARENT).unwrap()
    });
    let evidence = [(&parent, PARENT), (&picked, CHILD)];
    let preview = w.read_review(|ws| {
        let preview = ComponentReview::new(NAME, before, after)
            .unwrap()
            .preview(ws, &evidence)
            .unwrap();
        assert_eq!(preview.view("palette"), ws.slot("palette").unwrap().view());
        check_tree(
            preview.view(OWNER).unwrap(),
            phase.query(),
            if phase == Phase::Undo {
                OLD
            } else {
                NEW
            },
        );
        preview
    });
    let preview_us = start.elapsed().as_micros();
    let approved = authorize(root, renderer, phase, picked.revision());
    let file = root.join(FILE);
    let current = fs::read_to_string(&file).unwrap();
    assert_eq!(current, before);
    if approved {
        let patch = w.read_review(|ws| preview.approve(ws, &current).unwrap());
        let receipt = commit_reviewed(
            root.canonicalize().unwrap(),
            "component:command-palette",
            patch,
            || {},
        )
        .unwrap();
        assert_eq!(
            receipt.recv_timeout(Duration::from_secs(5)).unwrap(),
            Ok(())
        );
    }
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        if approved {
            after
        } else {
            before
        }
    );
    eprintln!(
        "mounted_review {}",
        json!({"phase":format!("{phase:?}"),"renderer":renderer,"revision":picked.revision(),"parent_revision":parent.revision(),"approved":approved,"query_bytes":phase.query().len(),"preview_us":preview_us,"through_disk_us":start.elapsed().as_micros()})
    );
    approved
}

pub fn loaded(ws: &Workspace, phase: Phase, approved: bool) -> String {
    let label = if approved {
        phase.after()
    } else {
        phase.before()
    };
    check(ws, phase, label);
    let revision = ws.component_revision(OWNER, CHILD).unwrap();
    let child = ws.capture_component(OWNER, &revision, CHILD).unwrap();
    let parent = ws
        .capture_component(
            "palette",
            &ws.component_revision("palette", PARENT).unwrap(),
            PARENT,
        )
        .unwrap();
    let updated = SOURCE.replace(&format!("\"{OLD}\""), &format!("\"{NEW}\""));
    ws.checked_component_path(
        NAME,
        if label == NEW {
            &updated
        } else {
            SOURCE
        },
        &[(&parent, PARENT), (&child, CHILD)],
    )
    .unwrap();
    revision
}
