//! Exercise the same fresh client and project as both native hosts.
#[path = "../../../../moonframe/src/e2e/palette_client.rs"]
mod client;
#[path = "../../../../moonframe/src/e2e/palette_fixture.rs"]
mod fixture;

use {
    crate::window_agent::{AgentClient, PrefixMode, WindowAgent, proposal::prefix::PrefixEdit},
    fixture::{CHILD, FILE, NAME, check_candidate, flip, project},
    moonframe_core::{ActionPermission, CaptureGrant, Data, SHELL, SemanticAction, Workspace},
    serde_json::{Value, json},
    std::{
        fs,
        sync::{Arc, mpsc::Receiver},
    },
};

const SOURCE: &str = include_str!("../../../../../app/components/command-palette.luau");
const PREFIX: &str = "Unavailable: ";
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: CHILD,
    inputs: &[],
};

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    queue: Receiver<PrefixEdit>,
}

fn grants(agent: WindowAgent) -> WindowAgent {
    agent.with_actions(ActionPermission::Read).with_inspection()
}

impl Session {
    fn new(
        ws: &mut Workspace,
        before: &str,
        mode: PrefixMode,
        configure: impl FnOnce(WindowAgent) -> WindowAgent,
    ) -> Self {
        let (agent, client) = WindowAgent::new(GRANT);
        let (agent, queue) = agent.with_prefix_proposals(NAME, before, mode);
        let mut agent = configure(agent);
        agent.install(ws, Arc::new(|| {}));
        Self {
            agent,
            client,
            queue,
        }
    }

    fn ask(&mut self, ws: &mut Workspace, request: Value) -> Value {
        let views = ws.views_run();
        let outcome = request["method"] == "outcome";
        let reply = self.client.submit(request).unwrap();
        assert!(!self.agent.drain_live(ws));
        assert_eq!(ws.views_run(), views);
        let reply = reply.try_recv().unwrap();
        let text = reply.to_string();
        for secret in [
            "Run B",
            "Save first",
            "Needs sync",
            "Local",
            "Hors ligne",
            "DISABLED_REASON_PREFIX",
            ".luau",
        ] {
            assert!(!text.contains(secret), "{text}");
        }
        if outcome {
            eprintln!("review-outcome {reply}");
        }
        reply
    }
}

fn pick(ws: &mut Workspace, id: &str) {
    let revision = ws.capture_pick_revision(CHILD).unwrap();
    let target = SemanticAction {
        action: "demo.choose".into(),
        id: id.into(),
    };
    ws.finish_capture_pick_with_action(|_| Some((CHILD.into(), Some((revision, target)))));
}

fn proposal(ws: &Workspace, id: &str) -> Value {
    json!({"method":"propose_prefix","owner":CHILD,"revision":ws.component_revision(CHILD,GRANT).unwrap(),
           "action":"demo.choose","id":id,"prefix":PREFIX})
}

fn filter(ws: &mut Workspace, query: &str) {
    ws.send(
        CHILD,
        CHILD,
        Data::map([("msg", "query".into()), ("value", query.into())]),
    );
}

#[test]
fn fresh_client_queues_one_edit_then_requires_a_new_host_grant_for_undo() {
    let dir = project(SOURCE);
    let file = dir.path().join(FILE);
    let mut ws = Workspace::open(dir.path(), false);
    filter(&mut ws, "run");
    ws.send(CHILD, CHILD, Data::map([("msg", "next".into())]));
    let mut mode = PrefixMode::Apply;
    let peers = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
    for (prefix, query, reason) in [
        (Some(PREFIX), "run", "Unavailable: Save first"),
        (None, "ru", "Needs sync"),
    ] {
        let source = fs::read_to_string(&file).unwrap();
        let mut session = Session::new(&mut ws, &source, mode, grants);
        pick(&mut ws, "b");
        let mut opposite = proposal(&ws, "b");
        if prefix.is_some() {
            opposite["method"] = json!("propose_prefix_undo");
            opposite.as_object_mut().unwrap().remove("prefix");
        }
        assert_eq!(
            session.ask(&mut ws, opposite),
            json!({"error":{"code":"unauthorized"}})
        );
        let receipt = client::request(prefix, |input| session.ask(&mut ws, input));
        assert_eq!(fs::read_to_string(&file).unwrap(), source);
        assert!(
            session
                .ask(&mut ws, json!({"method":"describe"}))
                .get("disabled_reason_prefix")
                .is_none()
        );
        let again = proposal(&ws, "b");
        assert_eq!(
            session.ask(&mut ws, again),
            json!({"error":{"code":"unauthorized"}})
        );
        let edit = session.queue.try_recv().unwrap();
        assert!(session.queue.try_recv().is_err());
        assert_eq!(edit.prefix(), prefix);
        assert_eq!(edit.target().id, "b");
        assert_eq!(
            edit.revision(),
            ws.component_revision(CHILD, GRANT).unwrap()
        );
        let captured = edit.capture(&ws, &peers).unwrap();
        let preview = captured.preview(&ws).unwrap();
        check_candidate(preview.view(CHILD).unwrap(), query, reason);
        let (patch, undo) = preview.approve(&ws, &source).unwrap();
        // Only this disposable test host writes the approved bytes.
        fs::write(&file, patch.apply_to(&source).unwrap()).unwrap();
        let written = edit.written().unwrap();
        receipt.verify("written", false, |input| session.ask(&mut ws, input));
        ws.reload();
        let _loaded = written.loaded(&ws, &peers).unwrap();
        receipt.verify("loaded", false, |input| session.ask(&mut ws, input));
        check_candidate(ws.slot(CHILD).unwrap().view().unwrap(), query, reason);
        let Some(undo) = undo else {
            assert!(prefix.is_none());
            break;
        };
        mode = PrefixMode::Undo(undo);
        flip(&mut ws);
        filter(&mut ws, "ru");
        check_candidate(
            ws.slot(CHILD).unwrap().view().unwrap(),
            "ru",
            "Unavailable: Needs sync",
        );
    }
    assert_eq!(fs::read_to_string(file).unwrap(), SOURCE);
}

#[test]
fn prefix_grant_never_implies_discovery_or_inspection() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open(dir.path(), false);
    for (read, inspect) in [(false, false), (false, true), (true, false)] {
        let mut session = Session::new(&mut ws, SOURCE, PrefixMode::Apply, |mut agent| {
            if read {
                agent = agent.with_actions(ActionPermission::Read);
            }
            if inspect {
                agent = agent.with_inspection();
            }
            agent
        });
        if read {
            pick(&mut ws, "b");
        } else {
            ws.finish_capture_pick(|_| Some(CHILD.into()));
        }
        let description = session.ask(&mut ws, json!({"method":"describe"}));
        assert!(!description.to_string().contains("propose_prefix"));
        assert!(description.get("disabled_reason_prefix").is_none());
        let request = proposal(&ws, "b");
        assert_eq!(
            session.ask(&mut ws, request),
            json!({"error":{"code":"unauthorized"}})
        );
        assert!(session.queue.try_recv().is_err());
        if !read && !inspect {
            assert_eq!(
                session.ask(&mut ws, json!({"method":"actions","owner":CHILD})),
                json!({"error":{"code":"unauthorized"}})
            );
        }
    }
}

#[test]
fn no_redirect_no_authority_injection_and_no_reuse_after_a_draw() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open(dir.path(), false);
    let mut session = Session::new(&mut ws, SOURCE, PrefixMode::Apply, grants);
    pick(&mut ws, "b");
    let request = proposal(&ws, "b");
    for field in ["source", "path", "approve", "change", "permission"] {
        let mut extra = request.clone();
        extra[field] = json!("forbidden");
        assert_eq!(session.client.submit(extra).unwrap_err(), "invalid_request");
    }
    for (key, value, code) in [
        ("owner", SHELL, "unauthorized"),
        ("id", "a", "denied"),
        ("id", "c", "denied"),
        ("action", "other", "denied"),
        ("revision", "old", "stale"),
        ("prefix", "x\"; return", "unsupported"),
    ] {
        let mut invalid = request.clone();
        invalid[key] = json!(value);
        assert_eq!(
            session.ask(&mut ws, invalid),
            json!({"error":{"code":code}})
        );
    }
    flip(&mut ws);
    let current = proposal(&ws, "b");
    assert_ne!(request, current);
    for stale in [request, current] {
        assert_eq!(
            session.ask(&mut ws, stale),
            json!({"error":{"code":"stale"}})
        );
    }
    assert!(session.queue.try_recv().is_err());
}

#[test]
fn only_the_original_disabled_public_hit_with_a_displayed_reason_qualifies() {
    for (id, source) in [
        (Some("a"), SOURCE),
        (None, SOURCE),
        (Some("b"), "stale source"),
    ] {
        let dir = project(SOURCE);
        let mut ws = Workspace::open(dir.path(), false);
        let mut session = Session::new(&mut ws, source, PrefixMode::Apply, grants);
        if let Some(id) = id {
            pick(&mut ws, id);
        } else {
            ws.finish_capture_pick(|_| Some(CHILD.into()));
        }
        let request = proposal(&ws, id.unwrap_or("b"));
        let reply = session.ask(&mut ws, request);
        assert_eq!(
            reply["error"]["code"],
            if source == SOURCE {
                "denied"
            } else {
                "stale"
            },
            "{reply}"
        );
        assert!(session.queue.try_recv().is_err());
    }
    let dir = project(SOURCE);
    let file = dir.path().join("main.luau");
    let parent = fs::read_to_string(&file).unwrap();
    fs::write(file, parent.replace("Save first", "")).unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    let mut session = Session::new(&mut ws, SOURCE, PrefixMode::Apply, grants);
    pick(&mut ws, "b");
    let request = proposal(&ws, "b");
    assert_eq!(
        session.ask(&mut ws, request),
        json!({"error":{"code":"denied"}})
    );
    assert!(session.queue.try_recv().is_err());
}

#[test]
fn missing_policy_late_opt_in_and_dropped_host_cannot_queue_a_proposal() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open(dir.path(), false);
    let (agent, client) = WindowAgent::new(GRANT);
    let mut agent = grants(agent);
    agent.install(&mut ws, Arc::new(|| {}));
    let (agent, queue) = agent.with_prefix_proposals(NAME, SOURCE, PrefixMode::Apply);
    let mut session = Session {
        agent,
        client,
        queue,
    };
    pick(&mut ws, "b");
    let request = proposal(&ws, "b");
    assert_eq!(
        session.ask(&mut ws, request.clone()),
        json!({"error":{"code":"unauthorized"}})
    );
    assert!(
        session
            .ask(&mut ws, json!({"method":"describe"}))
            .get("disabled_reason_prefix")
            .is_none()
    );
    assert!(session.queue.try_recv().is_err());

    let Session {
        mut agent,
        client,
        queue,
    } = Session::new(&mut ws, SOURCE, PrefixMode::Apply, grants);
    pick(&mut ws, "b");
    drop(queue);
    let response = client.submit(request).unwrap();
    assert!(!agent.drain_live(&mut ws));
    assert_eq!(
        response.try_recv().unwrap(),
        json!({"error":{"code":"revoked"}})
    );
}

fn queued(ws: &mut Workspace, source: &str) -> (Session, Value, PrefixEdit) {
    let mut session = Session::new(ws, source, PrefixMode::Apply, grants);
    pick(ws, "b");
    let proposal = proposal(ws, "b");
    let ack = session.ask(ws, proposal);
    let request = json!({"method":"outcome","proposal":ack["proposal"],"revision":ack["revision"]});
    assert_eq!(session.ask(ws, request.clone())["state"], "queued");
    let edit = session.queue.try_recv().unwrap();
    (session, request, edit)
}

#[test]
fn outcome_is_private_even_for_identical_picks_and_expires_on_release_or_new_input() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open(dir.path(), false);
    let (mut first, request, edit) = queued(&mut ws, SOURCE);
    let (mut second, other, replacement) = queued(&mut ws, SOURCE);
    assert_eq!(request["revision"], other["revision"]);
    assert_ne!(request["proposal"], other["proposal"]);
    let stale = json!({"error":{"code":"stale"}});
    for key in ["revision", "proposal"] {
        let mut bad = request.clone();
        bad[key] = json!("wrong");
        assert_eq!(first.ask(&mut ws, bad), stale);
    }
    for key in ["approve", "owner", "path", "undo", "state"] {
        let mut bad = request.clone();
        bad[key] = json!("yes");
        assert_eq!(first.client.submit(bad).unwrap_err(), "invalid_request");
    }
    edit.superseded();
    drop(replacement);
    assert_eq!(second.ask(&mut ws, request.clone()), stale);
    assert_eq!(first.ask(&mut ws, other.clone()), stale);
    assert_eq!(first.ask(&mut ws, request.clone())["state"], "superseded");
    assert_eq!(second.ask(&mut ws, other.clone())["state"], "denied");
    assert_eq!(
        first.ask(
            &mut ws,
            json!({"method":"release","revision":request["revision"]})
        ),
        json!({"released":true})
    );
    assert_eq!(first.ask(&mut ws, request), stale);
    flip(&mut ws);
    assert_eq!(second.ask(&mut ws, other), stale);
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), SOURCE);
}

#[test]
fn changed_file_is_a_conflict_without_write_authority() {
    let dir = project(SOURCE);
    let file = dir.path().join(FILE);
    let mut ws = Workspace::open(dir.path(), false);
    let (mut session, request, edit) = queued(&mut ws, SOURCE);
    let peers = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
    let captured = edit.capture(&ws, &peers).unwrap();
    let preview = captured.preview(&ws).unwrap();
    fs::write(&file, "independent edit").unwrap();
    assert_eq!(
        preview
            .approve(&ws, &fs::read_to_string(&file).unwrap())
            .err(),
        Some(moonframe_core::CaptureError::Stale)
    );
    edit.conflict();
    let result = session.ask(&mut ws, request);
    assert_eq!(result["state"], "conflict");
    assert_eq!(result["written"], false);
    assert_eq!(fs::read_to_string(file).unwrap(), "independent edit");
}

#[test]
fn approved_source_can_fail_during_real_reload_after_a_successful_write() {
    // Isolated preview deliberately skips initialization.
    let source = SOURCE.replace(
        "init = function(previous: State?)",
        r#"init = function(previous: State?)
        if previous then error("private initializer failure") end"#,
    );
    let dir = project(&source);
    let mut ws = Workspace::open(dir.path(), false);
    let (mut session, request, edit) = queued(&mut ws, &source);
    let peers = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
    let captured = edit.capture(&ws, &peers).unwrap();
    let preview = captured.preview(&ws).unwrap();
    let (patch, _) = preview.approve(&ws, &source).unwrap();
    fs::write(dir.path().join(FILE), patch.apply_to(&source).unwrap()).unwrap();
    let written = edit.written().unwrap();
    assert_eq!(session.ask(&mut ws, request.clone())["state"], "written");
    ws.reload();
    assert!(ws.slot(CHILD).unwrap().error().is_some());
    written.load_failed();
    let result = session.ask(&mut ws, request.clone());
    assert_eq!(result["state"], "load_failed", "{result}");
    assert_eq!(result["written"], true);
    assert_eq!(result["draw"], "unobserved");
    assert!(!result.to_string().contains("private"));
    fs::write(dir.path().join(FILE), SOURCE).unwrap();
    ws.reload();
    assert!(ws.slot(CHILD).unwrap().error().is_none());
    assert_eq!(
        session.ask(&mut ws, request),
        json!({"error":{"code":"stale"}})
    );
}

#[test]
fn intervening_source_after_write_never_gets_credit_for_the_reviewed_load() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open(dir.path(), false);
    let (mut session, request, edit) = queued(&mut ws, SOURCE);
    let peers = [SHELL, CHILD].map(|owner| CaptureGrant { owner, inputs: &[] });
    let captured = edit.capture(&ws, &peers).unwrap();
    let (patch, _) = captured.preview(&ws).unwrap().approve(&ws, SOURCE).unwrap();
    let file = dir.path().join(FILE);
    let approved = patch.apply_to(SOURCE).unwrap();
    fs::write(&file, &approved).unwrap();
    let written = edit.written().unwrap();
    // Same rendered result, different bytes.
    fs::write(&file, format!("{approved}\n")).unwrap();
    ws.reload();
    assert_eq!(
        written.loaded(&ws, &peers).err(),
        Some(moonframe_core::CaptureError::Stale)
    );
    let reply = session.ask(&mut ws, request.clone());
    assert_eq!(reply["state"], "superseded");
    assert_eq!(reply["written"], true);
    assert_eq!(reply["loaded_revision"], Value::Null);
    flip(&mut ws);
    assert_eq!(
        session.ask(&mut ws, request),
        json!({"error":{"code":"stale"}})
    );
}
