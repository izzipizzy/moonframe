//! Shared disposable project and host approval path for the native palette tests.
//! The control accepts two prepared sources. Host starts from a native
//! pick and reviews a proposal from a client with no project knowledge.
#[path = "palette_client.rs"]
mod client;
#[path = "palette_fixture.rs"]
mod fixture;
#[path = "palette_site.rs"]
pub(crate) mod site;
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
            AgentClient, PrefixMode, SiteMode, WindowAgent,
            proposal::{
                module::ComponentReview,
                site::{SiteEdit, SiteField, SiteGrant, SiteUndo, WrittenSite},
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

/// Only borrow the live window for snapshotting and final validation.
pub(crate) trait ReviewWindow {
    fn read_review<R>(&mut self, read: impl FnOnce(&Workspace) -> R) -> R;
}

impl ReviewWindow for Workspace {
    fn read_review<R>(&mut self, read: impl FnOnce(&Workspace) -> R) -> R {
        read(self)
    }
}

pub(crate) struct Host {
    job: bool,
    approval: Option<Receiver<SiteEdit>>,
    undo: Option<SiteUndo>,
    receipt: Option<client::Receipt>,
    written: Option<WrittenSite>,
}

impl Host {
    pub(crate) fn new() -> Self {
        Self {
            job: false,
            approval: None,
            undo: None,
            receipt: None,
            written: None,
        }
    }

    pub(crate) fn job() -> Self {
        Self {
            job: true,
            ..Self::new()
        }
    }

    fn owner(&self) -> &'static str {
        if self.job {
            site::OWNER
        } else {
            CHILD
        }
    }

    pub(crate) fn arm(&mut self) -> (WindowAgent, AgentClient) {
        self.arm_with(|| {
            SiteGrant::new(
                site::NAME,
                site::SOURCE,
                site::target(),
                "submit_label",
                SiteField::Label,
                site::LINE,
                &[("schedule", "Schedule job"), ("launch", "Launch build")],
            )
            .unwrap()
        })
    }

    pub(crate) fn arm_with(
        &mut self,
        job: impl FnOnce() -> SiteGrant,
    ) -> (WindowAgent, AgentClient) {
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: self.owner(),
            inputs: &[],
        });
        let agent = agent.with_actions(ActionPermission::Read).with_inspection();
        let (agent, queue) = match self.undo.take() {
            None if self.job => agent.with_site_proposals(SiteMode::Apply(job())),
            Some(undo) if self.job => agent.with_site_proposals(SiteMode::Undo(undo)),
            None => agent.with_prefix_proposals(NAME, SOURCE, PrefixMode::Apply),
            Some(undo) => {
                let source = undo.source().to_owned();
                agent.with_prefix_proposals(NAME, &source, PrefixMode::Undo(undo))
            },
        };
        assert!(self.approval.replace(queue).is_none());
        (agent, client)
    }

    pub(crate) fn propose(&mut self, undo: bool, ask: impl FnMut(Value) -> Value) {
        self.receipt = Some(client::request(
            (!undo).then_some(if self.job {
                "schedule"
            } else {
                REQUESTED
            }),
            Self::wire(undo, ask),
        ));
    }

    fn wire(undo: bool, mut ask: impl FnMut(Value) -> Value) -> impl FnMut(Value) -> Value {
        move |request: Value| {
            let reply = ask(request.clone());
            let wire = reply.to_string();
            for private in [
                "Queue task",
                "Schedule job",
                "Launch build",
                "Private project",
                "Pending ",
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
        }
    }

    pub(crate) fn verify(
        &self,
        undo: bool,
        state: &str,
        drawn: bool,
        ask: impl FnMut(Value) -> Value,
    ) {
        self.receipt
            .as_ref()
            .unwrap()
            .verify(state, drawn, Self::wire(undo, ask));
    }

    pub(crate) fn loaded(&mut self, ws: &Workspace) -> moonframe_providers::window_agent::Loaded {
        let grants = [SHELL, self.owner()].map(|owner| CaptureGrant { owner, inputs: &[] });
        self.written.take().unwrap().loaded(ws, &grants).unwrap()
    }

    pub(crate) fn publish<W: ReviewWindow>(
        &mut self,
        root: &Path,
        window: &mut W,
        undo: bool,
        pending_read: impl FnOnce(&Self, &mut W),
    ) {
        let queue = self.approval.take().unwrap();
        let edit = queue.try_recv().unwrap();
        assert!(queue.try_recv().is_err());
        let (name, file, source) = if self.job {
            (site::NAME, site::FILE, site::SOURCE)
        } else {
            (NAME, FILE, SOURCE)
        };
        assert_eq!(edit.name(), name);
        assert_eq!(edit.owner(), self.owner());
        if self.job {
            assert_eq!(edit.target(), &site::target());
        } else {
            assert_eq!(edit.target().action, "demo.choose");
            assert_eq!(edit.target().id, "b");
        }
        let grants = [SHELL, self.owner()].map(|owner| CaptureGrant { owner, inputs: &[] });
        let start = std::time::Instant::now();
        let captured = window.read_review(|ws| edit.capture(ws, &grants).unwrap());
        let (pending, job) = window.read_review(|ws| captured.prepare(ws).unwrap());
        let prepared = start.elapsed();
        let file = root.join(file);
        let baseline = file.clone();
        // This deterministic test driver waits. Live hosts can return to
        // the event loop and finish on a worker completion wake.
        let host_thread = std::thread::current().id();
        let (send, done) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            assert_ne!(std::thread::current().id(), host_thread);
            let started = std::time::Instant::now();
            let checked = job.run().unwrap();
            let replay = started.elapsed();
            send.send((checked, replay, fs::read_to_string(baseline).unwrap()))
                .unwrap();
        });
        pending_read(self, window);
        let (checked, replay, current) = done.recv_timeout(Duration::from_secs(5)).unwrap();
        let preview = pending.finish(checked).unwrap();
        eprintln!(
            "review_replay_us,undo={undo},capture_and_snapshot={},worker_replay_and_compare={}",
            prepared.as_micros(),
            replay.as_micros()
        );

        assert_eq!(
            if undo {
                edit.after()
            } else {
                edit.before()
            },
            source
        );
        if self.job {
            assert_eq!(
                if undo {
                    edit.before()
                } else {
                    edit.after()
                },
                source.replace("Queue task", "Schedule job")
            );
        } else {
            let (query, reason) = if undo {
                ("ru", "Needs sync")
            } else {
                ("run", "Unavailable: Save first")
            };
            check_candidate(preview.view(CHILD).unwrap(), query, reason);
        }
        assert_eq!(current, edit.before());
        let validation = std::time::Instant::now();
        let (patch, next) = window.read_review(|ws| {
            assert_eq!(preview.view(SHELL), ws.slot(SHELL).unwrap().view());
            preview.approve(ws, &current).unwrap()
        });
        eprintln!(
            "review_approval_us,undo={undo},revalidate={}",
            validation.elapsed().as_micros()
        );
        let receipt = commit_reviewed(
            root.canonicalize().unwrap(),
            &format!("component:{name}"),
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
        self.written = Some(edit.written().unwrap());
    }
}
