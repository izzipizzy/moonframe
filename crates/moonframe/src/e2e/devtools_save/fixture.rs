//! Shared by the two native hosts. Only the test driver waits for a receipt.
//! The client requests one offered token. The host owns both the temporary
//! project and the separate approval channel.
use {
    moonframe_core::{DEVTOOLS, Node, SemanticAction, Weight, Workspace},
    moonframe_providers::{
        source_files::{CommitError, commit_reviewed},
        window_agent::{
            WindowAgent,
            proposal::{ApprovedPatch, HintReview},
        },
    },
    serde_json::{Value, json},
    std::{
        fs,
        io::Write,
        path::{Path, PathBuf},
        sync::mpsc::Receiver,
        time::{Duration, Instant},
    },
    tempfile::{NamedTempFile, TempDir},
};

const SOURCE: &str = include_str!("../../../../../app/mods/devtools/main.luau");
pub(super) const HINT: &str = "saves, and the window reloads";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Case {
    Approved,
    Conflict,
    Denied,
    Replaced,
}

impl Case {
    pub(super) fn weight(self) -> Option<Weight> {
        match self {
            Self::Approved => Some(Weight::Semibold),
            Self::Conflict | Self::Replaced => Some(Weight::Bold),
            Self::Denied => None,
        }
    }
}

// A late FSEvents notification from fixture setup must not stand in for
// the actual write. Move the finished directory to the watched location.
pub(super) fn staged(initial: TempDir) -> TempDir {
    let watched = tempfile::tempdir().unwrap();
    fs::rename(initial.path(), watched.path()).unwrap();
    watched
}

pub(super) fn configure(agent: WindowAgent) -> (WindowAgent, Receiver<HintReview>) {
    agent.with_hint_proposals(SOURCE, HINT, SemanticAction {
        action: "devtools.save".into(),
        id: "source".into(),
    })
}

// Query comes from each host's live discovery of the drawn disabled action.
pub(super) fn propose(query: &Value, mut ask: impl FnMut(Value) -> Value) {
    let snapshot = ask(query.clone());
    assert_eq!(snapshot["item"]["disabled"], true);
    let mut request = query.clone();
    request["method"] = json!("explain");
    request["revision"] = snapshot["revision"].clone();
    let report = ask(request.clone());
    assert_eq!(report["declared"]["action"]["reason"], "clean");
    let change = report["proposal"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| **change == "hint_semibold")
        .unwrap();
    request["method"] = json!("propose");
    request["change"] = change.clone();
    assert_eq!(ask(request), json!({"proposed":true,"changed_styles":1}));
}

fn styled(weight: &str) -> String {
    let needle = format!(r#""{HINT}","#);
    assert_eq!(SOURCE.matches(&needle).count(), 1);
    SOURCE.replace(&needle, &format!(r#"{needle} weight = "{weight}","#))
}

pub(super) fn approve(
    review: HintReview,
    root: &Path,
) -> Receiver<Result<ApprovedPatch, &'static str>> {
    assert_eq!(review.owner(), DEVTOOLS);
    assert_eq!(review.change(), "hint_semibold");
    assert_eq!(review.before(), SOURCE);
    assert_eq!(review.after(), styled("semibold"));
    review.approve(&fs::read_to_string(target(root)).unwrap())
}

pub(super) fn target(root: &Path) -> PathBuf {
    root.join("mods/devtools/main.luau")
}

fn replace(file: &Path) {
    let mut other = NamedTempFile::new_in(file.parent().unwrap()).unwrap();
    other.write_all(styled("bold").as_bytes()).unwrap();
    other.persist(file).unwrap();
}

pub(super) struct Receipt {
    pub(super) start: Instant,
    pub(super) received: Instant,
    pub(super) result: Result<(), CommitError>,
}

// Both native test loops remain parked through the replacement. Their
// real watcher threads run independently and can already have woken.
pub(super) fn commit(root: &Path, patch: ApprovedPatch, case: Case) -> Receipt {
    let root = root.canonicalize().unwrap();
    let file = target(&root);
    assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
    let start = Instant::now();
    if case == Case::Conflict {
        replace(&file);
    }
    let allowed = if case == Case::Denied {
        "other"
    } else {
        DEVTOOLS
    };
    let done = commit_reviewed(root, allowed, patch, || {}).unwrap();
    let result = done.recv_timeout(Duration::from_secs(5)).unwrap();
    let received = Instant::now();
    match case {
        Case::Denied => assert_eq!(result, Err(CommitError::Denied)),
        Case::Conflict => assert_eq!(result, Err(CommitError::Conflict)),
        Case::Approved | Case::Replaced => {
            assert_eq!(result, Ok(()));
            assert_eq!(fs::read_to_string(&file).unwrap(), styled("semibold"));
            if case == Case::Replaced {
                replace(&file);
            }
        },
    }
    let expected = case
        .weight()
        .map_or_else(|| SOURCE.to_owned(), |weight| styled(weight.name()));
    assert_eq!(fs::read_to_string(&file).unwrap(), expected);
    Receipt {
        start,
        received,
        result,
    }
}

pub(super) fn loaded(ws: &Workspace, root: &Path, expected: Option<Weight>) {
    let slot = ws.slot(DEVTOOLS).unwrap();
    assert!(slot.error().is_none(), "{:?}", ws.problems());
    assert_eq!(slot.source(), Some(target(root).as_path()));
    let mut weights = Vec::new();
    hints(slot.view().unwrap(), &mut weights);
    assert_eq!(weights, [expected]);
}

fn hints(node: &Node, weights: &mut Vec<Option<Weight>>) {
    let children = match node {
        Node::Text(t) if t.text == HINT => return weights.push(t.weight),
        Node::Stack(stack) => &stack.children,
        Node::List(list) => &list.rows,
        _ => return,
    };
    for child in children {
        hints(child, weights);
    }
}
