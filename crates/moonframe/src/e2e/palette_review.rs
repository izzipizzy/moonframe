//! Shared disposable project and host approval path for the native palette tests.
//! The control accepts two prepared sources. Host starts from a native
//! pick and reviews a proposal from a client with no project knowledge.
#[path = "palette_client.rs"]
mod client;
#[path = "palette_fixture.rs"]
mod fixture;
#[path = "palette_sources.rs"]
mod sources;

pub(crate) use {fixture::flip, sources::Trial};
use {
    fixture::{CHILD, FILE, NAME, check_candidate},
    moonframe_core::{
        ActionPermission, ActionScope, CaptureGrant, SHELL, SemanticAction, Workspace,
    },
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            AgentClient, PrefixMode, WindowAgent,
            proposal::{
                module::ComponentReview,
                prefix::{PrefixEdit, PrefixUndo},
            },
        },
    },
    serde_json::{Value, json},
    std::{fs, path::Path, sync::mpsc::Receiver, time::Duration},
    tempfile::TempDir,
};

pub(crate) fn project(source: &str) -> TempDir {
    // Start the native watchers on a directory without pending setup writes.
    let stage = fixture::project(source);
    let dir = tempfile::tempdir().unwrap();
    fs::rename(stage.path(), dir.path()).unwrap();
    dir
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Change {
    Apply,
    Undo,
}

pub(crate) fn publish(root: &Path, ws: &Workspace, trial: &Trial, change: Change) {
    let (before, after, query, reason) = match change {
        Change::Apply => (
            &trial.starter,
            &trial.candidate,
            "run",
            "Local · Unavailable: Save first",
        ),
        Change::Undo => (&trial.candidate, &trial.starter, "ru", "Needs sync"),
    };
    let picked = ws
        .query_action(
            CHILD,
            ActionScope {
                permission: ActionPermission::Read,
                namespace: None,
            },
            &SemanticAction {
                action: "demo.choose".into(),
                id: "b".into(),
            },
        )
        .unwrap();
    assert!(picked.item.disabled && !picked.item.ambiguous);
    let grants = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
    let consumers = ws
        .component_consumers(NAME, &picked.owner, &picked.revision, &grants)
        .unwrap();
    let draws: Vec<_> = consumers
        .into_iter()
        .map(|(grant, revision)| {
            (
                ws.capture_component(grant.owner, &revision, grant).unwrap(),
                grant,
            )
        })
        .collect();
    let evidence: Vec<_> = draws.iter().map(|(draw, grant)| (draw, *grant)).collect();
    let review = ComponentReview::new(NAME, before, after)
        .unwrap()
        .preview(ws, &evidence)
        .unwrap();
    assert_eq!(review.view(SHELL), ws.slot(SHELL).unwrap().view());
    check_candidate(review.view(CHILD).unwrap(), query, reason);
    let file = root.join(FILE);
    let patch = review
        .approve(ws, &fs::read_to_string(&file).unwrap())
        .unwrap();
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
    assert_eq!(fs::read_to_string(file).unwrap(), *after);
}

const SOURCE: &str = include_str!("../../../../app/components/command-palette.luau");
const REQUESTED: &str = "Unavailable: ";

pub(crate) fn production_project() -> TempDir {
    project(SOURCE)
}

pub(crate) struct Host {
    approval: Option<Receiver<PrefixEdit>>,
    undo: Option<PrefixUndo>,
}

impl Host {
    pub(crate) fn new() -> Self {
        Self {
            approval: None,
            undo: None,
        }
    }

    pub(crate) fn arm(&mut self) -> (WindowAgent, AgentClient) {
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: CHILD,
            inputs: &[],
        });
        let agent = agent.with_actions(ActionPermission::Read).with_inspection();
        let (agent, queue) = match self.undo.take() {
            None => agent.with_prefix_proposals(NAME, SOURCE, PrefixMode::Apply),
            Some(undo) => {
                let source = undo.source().to_owned();
                agent.with_prefix_proposals(NAME, &source, PrefixMode::Undo(undo))
            },
        };
        assert!(self.approval.replace(queue).is_none());
        (agent, client)
    }

    pub(crate) fn propose(&self, undo: bool, mut ask: impl FnMut(Value) -> Value) {
        client::request((!undo).then_some(REQUESTED), |request| {
            let reply = ask(request.clone());
            let wire = reply.to_string();
            for private in [
                "Save first",
                "Needs sync",
                "Hors ligne",
                "Ignore me",
                "Local",
                "Run B",
                "DISABLED_REASON_PREFIX",
                ".luau",
            ] {
                assert!(!wire.contains(private), "private text in reply");
            }
            eprintln!(
                "journey-wire {}",
                json!({"undo":undo,"request":request,"reply":reply})
            );
            reply
        });
    }

    pub(crate) fn publish(&mut self, root: &Path, ws: &Workspace, undo: bool) {
        let queue = self.approval.take().unwrap();
        let edit = queue.try_recv().unwrap();
        assert!(queue.try_recv().is_err());
        assert_eq!(edit.name(), NAME);
        assert_eq!(edit.owner(), CHILD);
        assert_eq!(edit.target().action, "demo.choose");
        assert_eq!(edit.target().id, "b");
        let grants = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
        let captured = edit.capture(ws, &grants).unwrap();
        let preview = captured.preview(ws).unwrap();
        assert_eq!(preview.view(SHELL), ws.slot(SHELL).unwrap().view());
        let (query, reason) = if undo {
            assert_eq!(edit.after(), SOURCE);
            ("ru", "Needs sync")
        } else {
            assert_eq!(edit.before(), SOURCE);
            ("run", "Unavailable: Save first")
        };
        check_candidate(preview.view(CHILD).unwrap(), query, reason);
        let file = root.join(FILE);
        let current = fs::read_to_string(&file).unwrap();
        assert_eq!(current, edit.before());
        let (patch, next) = preview.approve(ws, &current).unwrap();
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
        assert_eq!(fs::read_to_string(file).unwrap(), edit.after());
        assert_eq!(next.is_some(), !undo);
        self.undo = next;
    }
}
