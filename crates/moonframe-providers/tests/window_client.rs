//! Exercise the public client against real picks, grants and Luau reloads.
#![allow(clippy::unwrap_used)]

#[path = "../../moonframe/src/e2e/palette_site.rs"]
mod fixture;

use {
    fixture::{LINE, NAME, OWNER, SOURCE, project, target},
    moonframe_core::{ActionPermission, CaptureGrant, Data, Workspace},
    moonframe_providers::window_agent::{
        AgentClient, SiteMode, WindowAgent,
        client::{Error, inspect, propose, undo},
        proposal::site::{SiteEdit, SiteField, SiteGrant},
    },
    serde_json::Value,
    std::sync::{Arc, mpsc::Receiver},
};

const GOAL: &str = "Describe later submission";

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    queue: Receiver<SiteEdit>,
}

impl Session {
    fn open(ws: &mut Workspace, grant: SiteGrant, inspect: bool) -> Self {
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: OWNER,
            inputs: &[],
        });
        let (agent, queue) = agent.with_site_proposals(SiteMode::Apply(grant));
        let mut agent = agent.with_actions(ActionPermission::Read);
        if inspect {
            agent = agent.with_inspection();
        }
        agent.install(ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(OWNER).unwrap();
        ws.finish_capture_pick_with_action(|_| Some((OWNER.into(), Some((revision, target())))));
        Self {
            agent,
            client,
            queue,
        }
    }

    fn send(&mut self, ws: &mut Workspace, request: Value) -> Value {
        let reply = self.client.submit(request.clone()).unwrap();
        let before = ws.views_run();
        assert!(!self.agent.drain_live(ws));
        assert_eq!(ws.views_run(), before);
        let result = reply.try_recv().unwrap();
        let exchange = format!("{request} {result}");
        for private in [
            "Schedule job",
            "Queue task",
            "Launch build",
            "Private project",
            ".luau",
        ] {
            assert!(!exchange.contains(private));
        }
        assert!(!request.to_string().contains(GOAL));
        result
    }
}

fn grant(later: &str, now: &str) -> SiteGrant {
    SiteGrant::new(
        NAME,
        SOURCE,
        target(),
        "submit_label",
        SiteField::Label,
        LINE,
        &[(later, "Schedule job"), (now, "Launch build")],
    )
    .unwrap()
}

fn offer(later: &str, now: &str) -> SiteGrant {
    grant(later, now)
        .with_public_intents(&[(later, GOAL), (now, "Describe immediate submission")])
        .unwrap()
}

fn submit(ws: &mut Workspace) {
    ws.send(
        OWNER,
        OWNER,
        Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
    );
}

#[test]
fn description_selects_either_opaque_key_and_host_can_still_refuse() {
    for (later, now) in [("c9", "c1"), ("c1", "c9")] {
        let root = project(SOURCE);
        let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
        let mut session = Session::open(&mut ws, offer(later, now), true);
        let send = |request| session.send(&mut ws, request);
        let proposal = propose("  describe LATER submission ", send).unwrap();
        assert_eq!(proposal.picked["owner"], OWNER);
        assert_eq!(proposal.explanation["declared"]["action"]["enabled"], true);
        let queued = proposal.outcome(|v| session.send(&mut ws, v)).unwrap();
        assert_eq!(queued["state"], "queued");
        let edit = session.queue.try_recv().unwrap();
        assert_eq!(edit.after(), SOURCE.replace("Queue task", "Schedule job"));
        drop(edit);
        let denied = proposal.outcome(|v| session.send(&mut ws, v)).unwrap();
        assert_eq!(denied["state"], "denied");
        assert!(denied.get("confirmation").is_none());
        assert_eq!(
            std::fs::read_to_string(root.path().join(fixture::FILE)).unwrap(),
            SOURCE
        );
    }
}

#[test]
fn no_guessing_from_keys_missing_descriptions_or_wrong_direction() {
    let root = project(SOURCE);
    let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
    let mut session = Session::open(&mut ws, grant("c9", "c1"), true);
    let info = inspect(|v| session.send(&mut ws, v)).unwrap();
    assert_eq!(info.status["current"], true);
    assert_eq!(
        propose(GOAL, |v| session.send(&mut ws, v)).unwrap_err(),
        Error::NoMatch
    );
    assert!(session.queue.try_recv().is_err());

    let mut session = Session::open(&mut ws, offer("c9", "c1"), false);
    assert!(matches!(
        propose(GOAL, |v| session.send(&mut ws, v)),
        Err(Error::Refused(_))
    ));
    assert!(session.queue.try_recv().is_err());

    let mut session = Session::open(&mut ws, offer("c9", "c1"), true);
    for word in ["c9", "later", ""] {
        assert_eq!(
            propose(word, |v| session.send(&mut ws, v)).unwrap_err(),
            Error::NoMatch
        );
    }
    assert!(matches!(
        undo(|v| session.send(&mut ws, v)),
        Err(Error::Refused(_))
    ));
    assert!(session.queue.try_recv().is_err());
}

#[test]
fn advancing_the_view_during_inspection_or_after_queueing_expires_the_pick() {
    for step in ["status", "picked", "explain", "propose_site"] {
        let root = project(SOURCE);
        let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
        let mut session = Session::open(&mut ws, offer("c9", "c1"), true);
        let result = propose(GOAL, |request| {
            let advance = request["method"] == step;
            let reply = session.send(&mut ws, request);
            if advance {
                submit(&mut ws);
            }
            reply
        });
        if step == "propose_site" {
            let proposal = result.unwrap();
            assert_eq!(
                proposal.outcome(|v| session.send(&mut ws, v)),
                Err(Error::Stale)
            );
        } else {
            assert_eq!(result.unwrap_err(), Error::Stale);
            assert!(session.queue.try_recv().is_err());
        }
        assert_eq!(
            inspect(|v| session.send(&mut ws, v)).unwrap_err(),
            Error::Stale
        );
    }
}

#[test]
fn duplicate_semantic_targets_cannot_identify_a_pick() {
    let source = SOURCE.replace(
        "ui.text \"Private project\"",
        "submit.row(state, ui.row { ui.text \"Other\" })",
    );
    let root = project(&source);
    let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
    let mut session = Session::open(&mut ws, offer("c9", "c1"), true);
    assert_eq!(
        propose(GOAL, |v| session.send(&mut ws, v)).unwrap_err(),
        Error::Refused("unsupported".into())
    );
    assert!(session.queue.try_recv().is_err());
}
