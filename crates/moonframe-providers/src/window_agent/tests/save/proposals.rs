//! A trusted reviewer and an untrusted peer on distinct channels.
use {
    crate::window_agent::{
        AgentClient, WindowAgent,
        proposal::HintReview,
        tests::save::{
            DEVTOOLS_SOURCE, HINT, ORIGINAL, Stream, check_draw, open_source, type_draft,
        },
    },
    moonframe_core::{ActionPermission, CaptureGrant, DEVTOOLS, SemanticAction, Workspace},
    serde_json::{Value, json},
    std::{
        sync::{
            Arc,
            mpsc::{Receiver, TryRecvError},
        },
        time::Duration,
    },
};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: DEVTOOLS,
    inputs: &[],
};

fn target() -> SemanticAction {
    SemanticAction {
        action: "devtools.save".into(),
        id: "source".into(),
    }
}

#[test]
fn discover_then_review_and_retain_exactly_one_hint_patch() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let (agent, client) = WindowAgent::new(GRANT);
    let (agent, reviews) = agent
        .with_actions(ActionPermission::Read)
        .with_inspection()
        .with_hint_proposals(DEVTOOLS_SOURCE, HINT, target());
    let mut stream = Stream::open(&mut ws, agent, client);
    let status = stream.ask(&mut ws, json!({"method":"status"}));
    let mut request = stream.discover_save(&mut ws);
    let (query, report) = stream.inspect(&mut ws, &request);
    assert_eq!(report["declared"]["action"]["reason"], "clean");
    let choices = report["proposal"]["changes"].as_array().unwrap();
    let choice = choices
        .iter()
        .find(|name| **name == "hint_semibold")
        .unwrap();
    request["method"] = json!("propose");
    request["change"] = choice.clone();
    request["revision"] = query["revision"].clone();
    let reply = stream.ask(&mut ws, request);
    assert_eq!(reply, json!({"proposed":true,"changed_styles":1}));
    assert_eq!(stream.edit(&mut ws, "verify", &status)["current"], true);
    for method in ["approve", "retain", "apply"] {
        assert!(stream.edit(&mut ws, method, &status).get("error").is_some());
    }

    // Only the host can see either source or approve. It can review and
    // compare on a separate thread without owning the workspace.
    let review = reviews.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(review.owner(), DEVTOOLS);
    assert_eq!(review.target(), &target());
    assert_eq!(review.change(), "hint_semibold");
    assert_eq!(review.before(), DEVTOOLS_SOURCE);
    let expected = DEVTOOLS_SOURCE.replace(
        &format!("\"{HINT}\","),
        &format!("\"{HINT}\", weight = \"semibold\","),
    );
    assert_eq!(review.after(), expected);
    let outcome = std::thread::spawn(move || review.approve(DEVTOOLS_SOURCE))
        .join()
        .unwrap();
    assert!(matches!(outcome.try_recv(), Err(TryRecvError::Empty)));
    assert!(!stream.drain(&mut ws));
    let retained = outcome.try_recv().unwrap().unwrap();
    assert_eq!(retained.owner(), DEVTOOLS);
    assert_eq!(stream.edit(&mut ws, "verify", &status)["matches"], true);
    stream.close(&mut ws);
    assert_eq!(retained.apply_to(DEVTOOLS_SOURCE).unwrap(), expected);
    assert_eq!(
        retained.apply_to(&format!("{DEVTOOLS_SOURCE}\n")),
        Err("conflict")
    );
    assert_eq!(retained.apply_to(&expected), Err("conflict"));
    check_draw(&ws, HINT, ORIGINAL);
    assert!(ws.take_requests().is_empty());
}

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    reviews: Receiver<HintReview>,
    revision: String,
}

impl Session {
    fn new(ws: &mut Workspace, source: &str) -> Self {
        let (agent, client) = WindowAgent::new(GRANT);
        let (mut agent, reviews) = agent.with_hint_proposals(source, HINT, target());
        agent = agent.with_inspection().with_actions(ActionPermission::Read);
        agent.install(ws, Arc::new(|| {}));
        ws.finish_capture_pick(|_| Some(DEVTOOLS.into()));
        let revision = ws.component_revision(DEVTOOLS, GRANT).unwrap();
        Self {
            agent,
            client,
            reviews,
            revision,
        }
    }

    fn request(&self) -> Value {
        json!({"method":"propose","owner":DEVTOOLS,"revision":self.revision,
            "action":target().action,"id":target().id,"change":"hint_bold"})
    }

    fn ask(&mut self, ws: &mut Workspace, input: Value) -> Value {
        let reply = self.client.submit(input).unwrap();
        assert!(!self.agent.drain_live(ws));
        reply.try_recv().unwrap()
    }

    fn review(&mut self, ws: &mut Workspace) -> HintReview {
        let reply = self.ask(ws, self.request());
        assert_eq!(reply, json!({"proposed":true,"changed_styles":1}));
        self.reviews.try_recv().unwrap()
    }
}

#[test]
fn a_changed_baseline_cannot_be_proposed_or_approved() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let changed = format!("-- unrelated change\n{DEVTOOLS_SOURCE}");
    let mut wrong = Session::new(&mut ws, &changed);
    assert_eq!(
        wrong.ask(&mut ws, wrong.request()),
        json!({"error":{"code":"stale"}})
    );
    assert!(wrong.reviews.try_recv().is_err());
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let review = session.review(&mut ws);
    assert!(
        review
            .after()
            .contains(&format!("\"{HINT}\", weight = \"bold\","))
    );
    let outcome = review.approve(&changed);
    assert!(matches!(outcome.try_recv(), Ok(Err("conflict"))));
    check_draw(&ws, HINT, ORIGINAL);
}

#[test]
fn new_input_revokes_an_outstanding_review() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let outcome = session.review(&mut ws).approve(DEVTOOLS_SOURCE);
    type_draft(&mut ws);
    assert!(!session.agent.drain_live(&mut ws));
    assert!(matches!(outcome.try_recv(), Ok(Err("stale"))));
}

#[test]
fn rejection_and_bad_requests_never_replace_the_reviewed_patch() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    for (field, value, code) in [
        ("owner", "shell", "unauthorized"),
        ("action", "another.action", "missing"),
        ("revision", "stale", "stale"),
        ("change", r#"bold", msg = "save"#, "unsupported"),
    ] {
        let mut request = session.request();
        request[field] = json!(value);
        assert_eq!(
            session.ask(&mut ws, request),
            json!({"error":{"code":code}})
        );
        assert!(matches!(
            session.reviews.try_recv(),
            Err(TryRecvError::Empty)
        ));
    }
    for field in ["source", "path", "text", "approved", "permission"] {
        let mut request = session.request();
        request[field] = json!("private");
        assert_eq!(
            session.client.submit(request).unwrap_err(),
            "invalid_request"
        );
    }
    let review = session.review(&mut ws);
    let mut replacement = session.request();
    replacement["change"] = json!("hint_semibold");
    assert_eq!(
        session.ask(&mut ws, replacement),
        json!({"error":{"code":"denied"}})
    );
    assert_eq!(review.change(), "hint_bold");
    review.reject();
    assert_eq!(
        session.ask(&mut ws, session.request()),
        json!({"error":{"code":"denied"}})
    );
    check_draw(&ws, HINT, ORIGINAL);
}

#[test]
fn every_grant_is_required_before_installation() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    for (discovery, inspection, proposal) in [
        (true, true, false),
        (true, false, true),
        (false, true, true),
        (false, false, true),
    ] {
        let (mut agent, client) = WindowAgent::new(GRANT);
        if discovery {
            agent = agent.with_actions(ActionPermission::Read);
        }
        if inspection {
            agent = agent.with_inspection();
        }
        let _reviews = if proposal {
            let (granted, reviews) = agent.with_hint_proposals(DEVTOOLS_SOURCE, HINT, target());
            agent = granted;
            Some(reviews)
        } else {
            agent = agent.with_edit(
                DEVTOOLS_SOURCE,
                DEVTOOLS_SOURCE.replace(HINT, "A separate change"),
                crate::window_agent::EditPermission::ApplyUndoAndRecover,
            );
            None
        };
        agent.install(&mut ws, Arc::new(|| {}));
        ws.finish_capture_pick(|_| Some(DEVTOOLS.into()));
        let (agent, reviews) = agent
            .with_actions(ActionPermission::Operate)
            .with_inspection()
            .with_hint_proposals(DEVTOOLS_SOURCE, HINT, target());
        assert!(matches!(
            reviews.try_recv(),
            Err(TryRecvError::Disconnected)
        ));
        let mut session = Session {
            agent,
            client,
            reviews,
            revision: ws.component_revision(DEVTOOLS, GRANT).unwrap(),
        };
        let desc = session.ask(&mut ws, json!({"method":"describe"}));
        assert!(!desc.to_string().contains("propose"));
        assert_eq!(
            session.ask(&mut ws, session.request()),
            json!({"error":{"code":"unauthorized"}})
        );
    }
}

#[test]
fn release_close_and_disconnect_revoke_queued_and_late_approvals() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    for mode in ["release", "close", "disconnect", "late"] {
        let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
        let review = session.review(&mut ws);
        let release = json!({"method":"release","revision":session.revision});
        if mode == "late" {
            assert_eq!(session.ask(&mut ws, release.clone())["released"], true);
        }
        let outcome = review.approve(DEVTOOLS_SOURCE);
        match mode {
            "release" => assert_eq!(session.ask(&mut ws, release.clone())["released"], true),
            "close" => assert!(!session.agent.close(&mut ws)),
            "disconnect" => {
                drop(session.client);
                assert!(!session.agent.drain_live(&mut ws));
            },
            _ => {},
        }
        assert!(matches!(outcome.try_recv(), Ok(Err("revoked"))));
    }
}

#[test]
fn bad_anchors_fail_closed_and_enabled_actions_cannot_request_review() {
    let duplicate = format!("{DEVTOOLS_SOURCE}\nui.text {{ \"{HINT}\", }},");
    for (source, hint) in [
        (duplicate.as_str(), HINT),
        (DEVTOOLS_SOURCE, "absent"),
        (DEVTOOLS_SOURCE, "bad\""),
    ] {
        let (agent, _client) = WindowAgent::new(GRANT);
        let (_agent, reviews) = agent.with_hint_proposals(source, hint, target());
        assert!(matches!(
            reviews.try_recv(),
            Err(TryRecvError::Disconnected)
        ));
    }
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    type_draft(&mut ws);
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let mut explain = session.request();
    explain.as_object_mut().unwrap().remove("change");
    explain["method"] = json!("explain");
    let report = session.ask(&mut ws, explain);
    assert_eq!(report["declared"]["action"]["reason"], "dirty");
    assert!(report.get("proposal").is_none());
    assert_eq!(
        session.ask(&mut ws, session.request()),
        json!({"error":{"code":"denied"}})
    );
}

#[test]
fn a_status_request_can_share_the_approval_turn_but_a_different_workspace_cannot() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let review = session.review(&mut ws);
    let status = session.client.submit(json!({"method":"status"})).unwrap();
    let outcome = review.approve(DEVTOOLS_SOURCE);
    assert!(!session.agent.drain_live(&mut ws));
    assert_eq!(status.try_recv().unwrap()["current"], true);
    drop(session.client);
    let patch = outcome.try_recv().unwrap().unwrap();
    assert_eq!(patch.owner(), DEVTOOLS);

    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let outcome = session.review(&mut ws).approve(DEVTOOLS_SOURCE);
    let other_dir = tempfile::tempdir().unwrap();
    let mut other = open_source(other_dir.path());
    assert!(!session.agent.drain_live(&mut other));
    assert!(matches!(outcome.try_recv(), Ok(Err("stale"))));
}

#[test]
fn no_host_receiver_means_no_successful_proposal() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    let mut session = Session::new(&mut ws, DEVTOOLS_SOURCE);
    let request = session.request();
    drop(session.reviews);
    let reply = session.client.submit(request).unwrap();
    assert!(!session.agent.drain_live(&mut ws));
    assert_eq!(
        reply.try_recv().unwrap(),
        json!({"error":{"code":"revoked"}})
    );
    check_draw(&ws, HINT, ORIGINAL);
}
