//! Shared acceptance test operator for GPUI and Rune. The host knows this
//! disposable project. The public client gets an intent and a connection.
use {
    moonframe_core::{ActionPermission, CaptureGrant, Data, Node, SemanticAction, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            AgentClient, WindowAgent,
            client::{self, Proposal},
            proposal::threshold::{
                ThresholdEdit, ThresholdGrant, ThresholdMode, ThresholdUndo, WrittenThreshold,
            },
        },
    },
    serde_json::Value,
    std::{
        fs,
        path::Path,
        sync::mpsc::{self, Receiver},
        time::{Duration, Instant},
    },
    tempfile::TempDir,
};

const OWNER: &str = "explorer#files";
const MODULE: &str = "explorer";
pub(crate) const FILE: &str = "mods/explorer/main.luau";
const SOURCE: &str = include_str!("../../../../app/mods/explorer/main.luau");
const INTENT: &str = "Show file sizes from 220 points";
const LIMIT: Duration = Duration::from_secs(5);
pub(crate) const SHELL: &str = r#"
return mod {
    view = function()
        local width = 239
        return ui.row { grow = true, gap = "none",
            ui.column { class = "pane", width = width, shrink = false,
                ui.mount { "explorer", id = "files", props = { framed = true, id = "files", paneWidth = width } },
            },
        }
    end,
}
"#;

pub(crate) fn project(stage: TempDir) -> TempDir {
    let path = stage.path().join(FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, SOURCE).unwrap();
    // Do not confuse delayed setup writes with a reviewed publication.
    let root = tempfile::tempdir().unwrap();
    fs::rename(stage.path(), root.path()).unwrap();
    root
}

pub(crate) fn files() -> Data {
    let file = |name: &str| Data::map([("name", Data::from(name))]);
    let dir = |name: &str| Data::map([("name", Data::from(name)), ("dir", Data::Bool(true))]);
    // Match the files provider. Explorer stops scanning for folders at the first file.
    let items = vec![
        dir("docs"),
        dir("tests"),
        Data::map([
            ("name", Data::from("main.rs")),
            ("size", Data::Integer(12000)),
        ]),
    ];
    Data::map([
        ("root", Data::from("sample")),
        ("path", Data::from("/sample")),
        ("available", Data::Bool(true)),
        (
            "dirs",
            Data::map([
                ("", Data::List(items)),
                ("docs", Data::List(vec![file("notes.txt")])),
                ("tests", Data::List(vec![file("case.rs")])),
            ]),
        ),
    ])
}

fn target() -> SemanticAction {
    SemanticAction {
        action: "explorer.select".into(),
        id: "/sample/main.rs".into(),
    }
}

pub(crate) fn state(ws: &Workspace, newer: bool) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    let selected = if newer {
        "docs/notes.txt"
    } else {
        "main.rs"
    };
    assert_eq!(
        state.get("selected"),
        Some(&Data::from(selected)),
        "{state:?}"
    );
    assert_eq!(state.get("selectedRoot"), Some(&Data::from("/sample")));
    for folder in ["docs", "tests"] {
        assert_eq!(
            state.get("open").and_then(|v| v.get(folder)),
            newer.then_some(&Data::Bool(true)),
            "{state:?}"
        );
    }
}

pub(crate) fn after_down(ws: &Workspace) {
    state(ws, true);
    let current = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    assert_eq!(current.get("cursor"), Some(&Data::Integer(1)));
}

fn has_text(node: &Node, needle: &str) -> bool {
    match node {
        Node::Text(text) => text.text == needle,
        Node::Stack(stack) => stack.children.iter().any(|child| has_text(child, needle)),
        Node::List(list) => list.rows.iter().any(|row| has_text(row, needle)),
        _ => false,
    }
}

fn grants() -> [CaptureGrant<'static>; 2] {
    [MODULE, OWNER].map(|owner| CaptureGrant {
        owner,
        inputs: &["files"],
    })
}

pub(crate) struct Session {
    queue: Receiver<ThresholdEdit>,
    undo: bool,
}

impl Session {
    pub(crate) fn arm(previous: Option<ThresholdUndo>) -> (Self, WindowAgent, AgentClient) {
        let undo = previous.is_some();
        let mode = match previous {
            Some(record) => ThresholdMode::Undo(record),
            None => ThresholdMode::Apply(
                ThresholdGrant::new(
                    MODULE,
                    SOURCE,
                    target(),
                    "file_size",
                    "SIZE_MIN_WIDTH",
                    240,
                    &[
                        ("compact", 220, INTENT),
                        ("wide", 260, "Show file sizes from 260 points"),
                    ],
                )
                .unwrap(),
            ),
        };
        let (agent, client) = WindowAgent::new(grants()[1]);
        let (agent, queue) = agent
            .with_actions(ActionPermission::Read)
            .with_inspection()
            .with_threshold_proposals(mode);
        (Self { queue, undo }, agent, client)
    }

    pub(crate) fn propose(&self, mut send: impl FnMut(Value) -> Value) -> Proposal {
        let start = Instant::now();
        let proposal = if self.undo {
            client::undo(&mut send)
        } else {
            client::propose(INTENT, &mut send)
        }
        .unwrap();
        let layout = &proposal.explanation["declared"]["layout"];
        assert_eq!(layout["feature"], "file_size", "{layout}");
        assert_eq!(layout["input"], "prop");
        assert_eq!(layout["width"], 239);
        assert_eq!(
            layout["minimum"],
            if self.undo {
                220
            } else {
                240
            }
        );
        assert_eq!(layout["shown"], self.undo);
        assert_eq!(
            layout["comparison"],
            if self.undo {
                ">="
            } else {
                "<"
            }
        );
        assert_eq!(proposal.outcome(&mut send).unwrap()["state"], "queued");
        eprintln!(
            "vision_discovery,undo={},us={},layout={layout}",
            self.undo,
            start.elapsed().as_micros()
        );
        proposal
    }

    // The test waits for the worker. No native event loop runs file I/O.
    pub(crate) fn publish(
        self,
        root: &Path,
        ws: &Workspace,
    ) -> (WrittenThreshold, Option<ThresholdUndo>) {
        let edit = self.queue.try_recv().unwrap();
        assert!(self.queue.try_recv().is_err());
        assert_eq!(edit.owner(), OWNER);
        assert_eq!(edit.target(), &target());
        let file = root.join(FILE);
        let grants = grants();
        let start = Instant::now();
        let (pending, job) = edit.prepare(ws, &grants).unwrap();
        let prepared = start.elapsed();
        let baseline = file.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let checked = job.run();
            tx.send((checked, fs::read_to_string(baseline))).unwrap();
        });
        let (checked, source) = rx.recv_timeout(LIMIT).unwrap();
        let preview = pending.finish(checked.unwrap()).unwrap();
        let view = preview.view();
        assert!(has_text(view, "main.rs"));
        assert_eq!(has_text(view, "12 KB"), !self.undo);
        for file in ["notes.txt", "case.rs"] {
            assert_eq!(has_text(view, file), self.undo);
        }
        let current = source.unwrap();
        assert_eq!(current, edit.before());
        let (patch, next) = preview.approve(ws, &current).unwrap();
        assert_eq!(next.is_some(), !self.undo);
        let approved = start.elapsed();
        let receipt = commit_reviewed(root.canonicalize().unwrap(), MODULE, patch, || {}).unwrap();
        assert_eq!(receipt.recv_timeout(LIMIT).unwrap(), Ok(()));
        assert_eq!(fs::read_to_string(file).unwrap(), edit.after());
        assert_eq!(
            if self.undo {
                edit.after()
            } else {
                edit.before()
            },
            SOURCE
        );
        eprintln!(
            "vision_review,undo={},prepare_us={},approval_us={},written_us={}",
            self.undo,
            prepared.as_micros(),
            approved.as_micros(),
            start.elapsed().as_micros()
        );
        (edit.written().unwrap(), next)
    }
}

pub(crate) fn confirm(ws: &Workspace, written: WrittenThreshold) {
    written.loaded(ws, &grants()).unwrap().drawn();
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    let visible = ws
        .list(OWNER, "tree")
        .unwrap()
        .rows
        .iter()
        .any(|row| has_text(row, "12 KB"));
    let open = state.get("open").unwrap();
    let folders = ["docs", "tests"]
        .iter()
        .filter(|dir| open.get(dir) == Some(&Data::Bool(true)))
        .count();
    eprintln!(
        "vision_state,folders={folders},selected={},size={visible}",
        state.get("selected").unwrap().as_str().unwrap()
    );
}

pub(crate) fn verify(proposal: &Proposal, mut send: impl FnMut(Value) -> Value) {
    let reply = proposal.outcome(&mut send).unwrap();
    assert_eq!(reply["state"], "loaded");
    assert_eq!(reply["draw"], "observed");
    assert_eq!(reply["presentation"], "unsupported");
    eprintln!("vision_receipt,{reply}");
}
