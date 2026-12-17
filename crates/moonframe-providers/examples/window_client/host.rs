//! A scripted reviewer for the disposable job-card test application.
//! A desktop host would schedule the review job and file I/O off the UI thread.

#[path = "../../../moonframe/src/e2e/palette_site.rs"]
#[allow(clippy::unwrap_used)]
mod fixture;

use {
    fixture::{FILE, LINE, NAME, OWNER, SOURCE, target},
    moonframe_core::{ActionPermission, CaptureGrant, Data, SHELL, TextOf, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            AgentClient, SiteMode, WindowAgent,
            proposal::site::{SiteEdit, SiteField, SiteGrant, SiteUndo, WrittenSite},
        },
    },
    serde_json::{Value, json},
    std::{
        error::Error,
        fs,
        sync::{Arc, mpsc::Receiver},
    },
    tempfile::TempDir,
};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &[],
};
const PEERS: &[CaptureGrant<'static>] = &[
    CaptureGrant {
        owner: SHELL,
        inputs: &[],
    },
    GRANT,
];

pub struct Demo {
    root: TempDir,
    ws: Workspace,
    session: Session,
    undo: Option<SiteUndo>,
}

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    queue: Receiver<SiteEdit>,
}

fn pick(ws: &mut Workspace, mode: SiteMode) -> Result<Session, Box<dyn Error>> {
    let (agent, client) = WindowAgent::new(GRANT);
    let (agent, queue) = agent.with_site_proposals(mode);
    let mut agent = agent.with_actions(ActionPermission::Read).with_inspection();
    agent.install(ws, Arc::new(|| {}));
    let revision = ws.capture_pick_revision(OWNER).ok_or("no job card")?;
    ws.finish_capture_pick_with_action(|_| Some((OWNER.into(), Some((revision, target())))));
    Ok(Session {
        agent,
        client,
        queue,
    })
}

impl Demo {
    pub fn open() -> Result<Self, Box<dyn Error>> {
        let root = fixture::project(SOURCE);
        let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
        let site = SiteGrant::new(
            NAME,
            SOURCE,
            target(),
            "submit_label",
            SiteField::Label,
            LINE,
            &[("c9", "Schedule job"), ("c1", "Launch build")],
        )?
        .with_public_intents(&[
            ("c9", "Describe submission for a later time"),
            ("c1", "Describe immediate submission"),
        ])?;
        let session = pick(&mut ws, SiteMode::Apply(site))?;
        Ok(Self {
            root,
            ws,
            session,
            undo: None,
        })
    }

    pub fn connection(&mut self) -> impl FnMut(Value) -> Value + '_ {
        move |request| {
            let session = &mut self.session;
            let reply = session.client.submit(request).and_then(|rx| {
                session.agent.drain_live(&mut self.ws);
                rx.try_recv().map_err(|_| "missing_reply")
            });
            reply.unwrap_or_else(|code| json!({"error":{"code":code}}))
        }
    }

    pub fn review_and_publish(&mut self) -> Result<WrittenSite, Box<dyn Error>> {
        let edit = self.session.queue.try_recv()?;
        let captures = edit.capture(&self.ws, PEERS)?;
        let preview = captures.preview(&self.ws)?;
        let file = self.root.path().join(FILE);
        let baseline = fs::read_to_string(&file)?;
        if preview.view(OWNER).is_none() || baseline != edit.before() {
            return Err("missing preview or changed source".into());
        }
        let (patch, undo) = preview.approve(&self.ws, &baseline)?;
        let root = self.root.path().canonicalize()?;
        commit_reviewed(root, &format!("component:{NAME}"), patch, || {})?.recv()??;
        self.undo = undo;
        edit.written().ok_or_else(|| "missing receipt".into())
    }

    pub fn reload(&mut self, written: WrittenSite) -> Result<(), Box<dyn Error>> {
        self.ws.reload();
        let _loaded = written.loaded(&self.ws, PEERS)?;
        Ok(())
    }

    fn submit(&mut self) {
        self.ws.send(
            SHELL,
            OWNER,
            Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
        );
    }

    pub fn submit_and_pick_again(&mut self) -> Result<(), Box<dyn Error>> {
        self.submit();
        let undo = self.undo.take().ok_or("no approved edit")?;
        self.session = pick(&mut self.ws, SiteMode::Undo(undo))?;
        Ok(())
    }

    pub fn check_restored(&self) -> Result<(), Box<dyn Error>> {
        let text = self
            .ws
            .drawn_text(&TextOf::Mod(OWNER.into()))
            .ok_or("job card unavailable")?;
        if !text.contains("Pending 1")
            || !text.contains("Queue task")
            || fs::read_to_string(self.root.path().join(FILE))? != SOURCE
        {
            return Err("undo did not preserve the submission and restore the original".into());
        }
        Ok(())
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use {
        crate::host::{Demo, fixture::OWNER},
        moonframe_core::TextOf,
        moonframe_providers::window_agent::client::{self, Proposal},
        std::error::Error,
    };

    fn verify(host: &mut Demo, proposal: &Proposal) -> Result<(), Box<dyn Error>> {
        assert_eq!(proposal.outcome(host.connection())?["state"], "queued");
        let written = host.review_and_publish()?;
        let receipt = proposal.outcome(host.connection())?;
        assert_eq!(receipt["state"], "written");
        assert!(receipt.get("confirmation").is_none());
        host.reload(written)?;
        let receipt = proposal.outcome(host.connection())?;
        assert_eq!(receipt["state"], "loaded");
        assert_eq!(receipt["draw"], "unobserved");
        assert_eq!(receipt["presentation"], "unsupported");
        Ok(())
    }

    #[test]
    fn each_offered_intent_loads_and_fresh_undo_keeps_work() -> Result<(), Box<dyn Error>> {
        for (intent, label) in [
            ("Describe immediate submission", "Launch build"),
            ("Describe submission for a later time", "Schedule job"),
        ] {
            let mut host = Demo::open()?;
            let apply = client::propose(intent, host.connection())?;
            verify(&mut host, &apply)?;
            let loaded = apply.outcome(host.connection())?;
            assert_eq!(loaded["confirmation"]["intent"], intent);
            assert!(
                host.ws
                    .drawn_text(&TextOf::Mod(OWNER.into()))
                    .is_some_and(|s| s.contains(label))
            );
            host.submit_and_pick_again()?;
            assert_eq!(apply.outcome(host.connection()), Err(client::Error::Stale));
            let undo = client::undo(host.connection())?;
            assert_ne!(undo.picked["revision"], loaded["loaded_revision"]);
            verify(&mut host, &undo)?;
            host.check_restored()?;
        }
        Ok(())
    }

    #[test]
    fn update_between_receipt_and_live_query_invalidates_confirmation() -> Result<(), Box<dyn Error>>
    {
        let mut host = Demo::open()?;
        let apply = client::propose("Describe immediate submission", host.connection())?;
        let written = host.review_and_publish()?;
        host.reload(written)?;
        let mut queried = false;
        let result = apply.outcome(|request| {
            if request["method"] == "query" {
                queried = true;
                host.submit();
            }
            host.connection()(request)
        });
        assert!(queried);
        assert_eq!(result, Err(client::Error::Stale));
        Ok(())
    }
}
