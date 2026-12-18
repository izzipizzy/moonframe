//! Real shipped view, isolated Luau workers, conditional publication and reload.
use {
    crate::{
        source_files::{CommitError, commit_reviewed},
        window_agent::{
            AgentClient, WindowAgent,
            proposal::threshold::{ThresholdEdit, ThresholdGrant, ThresholdMode, ThresholdUndo},
            tests::{REVIEWED_WRITES, assert_unwritten},
        },
    },
    moonframe_core::{ActionPermission, CaptureGrant, Data, SemanticAction, Workspace},
    serde_json::{Value, json},
    std::{
        fs,
        sync::{Arc, mpsc::Receiver},
        time::Duration,
    },
    tempfile::TempDir,
};

const SOURCE: &str = include_str!("../../../../../app/mods/explorer/main.luau");
const FILE: &str = "mods/explorer/main.luau";
const OWNER: &str = "explorer#files";
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &["files"],
};
const GRANTS: &[CaptureGrant<'static>] = &[GRANT, CaptureGrant {
    owner: "explorer",
    inputs: &["files"],
}];
const INTENT: &str = "Show file sizes from 220 points";

fn target() -> SemanticAction {
    SemanticAction {
        action: "explorer.select".into(),
        id: "/sample/main.rs".into(),
    }
}

fn offer(source: &str) -> ThresholdMode {
    ThresholdMode::Apply(
        ThresholdGrant::new(
            "explorer",
            source,
            target(),
            "file_size",
            "SIZE_MIN_WIDTH",
            240,
            &[("c1", 220, INTENT)],
        )
        .unwrap(),
    )
}

fn project(source: &str, extra: &str) -> (TempDir, Workspace) {
    pane(source, extra, "paneWidth=239")
}

fn pane(source: &str, extra: &str, props: &str) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("mods/explorer")).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    fs::write(root.join(FILE), source).unwrap();
    fs::write(
        root.join("components/file-icon.luau"),
        include_str!("../../../../../app/components/file-icon.luau"),
    )
    .unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod {view=function()
        return ui.row {
            ui.mount { "explorer", id="files", props={framed=true,id="files",PROPS} },
            EXTRA
        }
    end}"#
            .replace("EXTRA", extra)
            .replace("PROPS", props),
    )
    .unwrap();
    let mut ws = Workspace::open_for_window(root, false, None, [("messaging".into(), true)].into());
    let files = ["main.rs", "other.rs"]
        .into_iter()
        .map(|name| {
            Data::map([
                ("name", name.into()),
                ("dir", false.into()),
                ("ignored", false.into()),
                ("size", Data::Integer(123)),
            ])
        })
        .collect();
    ws.set_host(
        "files",
        Data::map([
            ("root", "sample".into()),
            ("path", "/sample".into()),
            ("available", true.into()),
            ("dirs", Data::map([("", Data::List(files))])),
        ]),
    );
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    queue: Receiver<ThresholdEdit>,
    request: Value,
}

impl Session {
    fn open(ws: &mut Workspace, mode: ThresholdMode, inspect: bool) -> Self {
        Self::pick(ws, mode, inspect, target())
    }

    fn pick(
        ws: &mut Workspace,
        mode: ThresholdMode,
        inspect: bool,
        picked: SemanticAction,
    ) -> Self {
        let undo = matches!(mode, ThresholdMode::Undo(_));
        let (agent, client) = WindowAgent::new(GRANT);
        let (agent, queue) = agent.with_threshold_proposals(mode);
        let mut agent = agent.with_actions(ActionPermission::Read);
        if inspect {
            agent = agent.with_inspection();
        }
        agent.install(ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(OWNER).unwrap();
        ws.finish_capture_pick_with_action(|_| {
            Some((OWNER.into(), Some((revision.clone(), picked.clone()))))
        });
        let mut request = json!({"method":"propose_site_undo","owner":OWNER,"action":picked.action,"id":picked.id,"revision":revision});
        if !undo {
            request["method"] = json!("propose_site");
            request["change"] = json!("c1");
        }
        Self {
            agent,
            client,
            queue,
            request,
        }
    }

    fn ask(&mut self, ws: &mut Workspace, input: Value) -> Value {
        let reply = self.client.submit(input).unwrap();
        assert!(!self.agent.drain_live(ws));
        let value = reply.try_recv().unwrap();
        for private in [".luau", "SIZE_MIN_WIDTH", "ui.text", "123 B"] {
            assert!(!value.to_string().contains(private));
        }
        value
    }

    fn propose(&mut self, ws: &mut Workspace) -> (ThresholdEdit, Value) {
        let ack = self.ask(ws, self.request.clone());
        assert_eq!(ack["proposed"], true, "{ack}");
        (
            self.queue.try_recv().unwrap(),
            json!({"method":"outcome","revision":ack["revision"],"proposal":ack["proposal"]}),
        )
    }

    fn publish(
        &mut self,
        dir: &TempDir,
        ws: &mut Workspace,
        minimum: u32,
    ) -> Option<ThresholdUndo> {
        let desc = self.ask(ws, json!({"method":"describe"}));
        assert_eq!(desc["edit_site"]["field"], "threshold");
        let (edit, outcome) = self.propose(ws);
        assert_eq!(self.ask(ws, outcome.clone())["state"], "queued");
        let (pending, job) = edit.prepare(ws, GRANTS).unwrap();
        let checked = std::thread::spawn(move || job.run())
            .join()
            .unwrap()
            .unwrap();
        let preview = pending.finish(checked).unwrap();
        let current = fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert_eq!(current, edit.before());
        let (patch, undo) = preview.approve(ws, &current).unwrap();
        let receipt =
            commit_reviewed(dir.path().canonicalize().unwrap(), "explorer", patch, || {}).unwrap();
        let result = receipt.recv_timeout(Duration::from_secs(5)).unwrap();
        if !REVIEWED_WRITES {
            assert_eq!(result, Err(CommitError::Unsupported));
            assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), current);
            drop(edit);
            assert_unwritten(&self.ask(ws, outcome));
            return None;
        }
        assert_eq!(result, Ok(()));
        assert_eq!(undo.is_some(), edit.after() != SOURCE);
        assert_eq!(
            fs::read_to_string(dir.path().join(FILE)).unwrap(),
            edit.after()
        );
        let written = edit.written().unwrap();
        assert_eq!(self.ask(ws, outcome.clone())["state"], "written");
        ws.reload();
        let _loaded = written.loaded(ws, GRANTS).unwrap();
        let result = self.ask(ws, outcome);
        assert_eq!(result["state"], "loaded", "{result}");
        if undo.is_some() {
            assert_eq!(result["confirmation"]["intent"], INTENT);
        }
        let report = crate::to_json(&ws.explain_row(OWNER, &target(), false).unwrap());
        assert_eq!(report["declared"]["layout"]["minimum"], minimum);
        undo
    }
}

#[test]
fn shipped_threshold_and_fresh_undo_keep_new_selection() {
    let (dir, mut ws) = project(SOURCE, "");
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let mut explain = session.request.clone();
    explain["method"] = json!("explain");
    explain.as_object_mut().unwrap().remove("change");
    let report = session.ask(&mut ws, explain);
    let layout = &report["declared"]["layout"];
    assert_eq!(layout["width"], 239, "{report}");
    assert_eq!(layout["shown"], false);
    let Some(undo) = session.publish(&dir, &mut ws, 220) else {
        return;
    };
    ws.send(
        OWNER,
        OWNER,
        Data::map([("select", "other.rs".into()), ("root", "/sample".into())]),
    );
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("selected"), Some(&Data::from("other.rs")));
    let mut fresh = Session::open(&mut ws, ThresholdMode::Undo(undo), true);
    assert!(fresh.publish(&dir, &mut ws, 240).is_none());
    assert_eq!(ws.slot(OWNER).unwrap().state().unwrap().unwrap(), state);
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), SOURCE);
}

#[test]
fn only_unique_integer_sites_and_closed_public_choices() {
    let make = |source: &str, choices: &[(&str, u32, &str)]| {
        ThresholdGrant::new(
            "explorer",
            source,
            target(),
            "file_size",
            "SIZE_MIN_WIDTH",
            240,
            choices,
        )
    };
    for source in [
        "local SIZE_MIN_WIDTH = 240 + 1",
        "-- local SIZE_MIN_WIDTH = 240",
        "local SIZE_MIN_WIDTH = 240\nlocal SIZE_MIN_WIDTH = 240",
    ] {
        assert!(make(source, &[("c1", 220, INTENT)]).is_err());
    }
    for choices in [
        vec![],
        vec![("c1", 240, INTENT)],
        vec![("c1", 100_001, INTENT)],
        vec![("c1", 220, INTENT), ("c1", 210, "Another option")],
        vec![("c1", 220, INTENT), ("c2", 210, INTENT)],
        vec![("../path", 220, INTENT)],
        vec![("c1", 220, "print('hello')")],
    ] {
        assert!(make(SOURCE, &choices).is_err());
    }
}

#[test]
fn deny_missing_inspection_wrong_source_target_choice_and_stale_pick() {
    let (_dir, mut ws) = project(SOURCE, "");
    for (site, inspect, code) in [
        (offer(SOURCE), false, "unauthorized"),
        (offer(&format!("{SOURCE}\n")), true, "stale"),
    ] {
        let mut session = Session::open(&mut ws, site, inspect);
        assert_eq!(
            session.ask(&mut ws, session.request.clone())["error"]["code"],
            code
        );
        assert!(session.queue.try_recv().is_err());
    }
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    for (key, value, code) in [
        ("id", "/sample/other.rs", "denied"),
        ("change", "220", "unsupported"),
        ("owner", "explorer", "unauthorized"),
    ] {
        let mut request = session.request.clone();
        request[key] = json!(value);
        assert_eq!(session.ask(&mut ws, request)["error"]["code"], code);
    }
    for key in ["source", "path", "after", "code"] {
        let mut request = session.request.clone();
        request[key] = json!("malformed");
        assert_eq!(
            session.client.submit(request).unwrap_err(),
            "invalid_request"
        );
    }
    ws.send(OWNER, OWNER, Data::map([("move", Data::Integer(1))]));
    assert_eq!(
        session.ask(&mut ws, session.request.clone())["error"]["code"],
        "stale"
    );
    assert!(session.queue.try_recv().is_err());
}

#[test]
fn unreviewed_mount_or_missing_base_grant_blocks_review() {
    let (_dir, mut ws) = project(
        SOURCE,
        r#"ui.mount { "explorer", id="other", props={framed=true,id="other",paneWidth=239} }"#,
    );
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    assert_eq!(
        session.ask(&mut ws, session.request.clone())["error"]["code"],
        "denied"
    );
    assert!(session.queue.try_recv().is_err());
    let (_dir, mut ws) = project(SOURCE, "");
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let (edit, outcome) = session.propose(&mut ws);
    assert!(edit.prepare(&ws, &[GRANT]).is_err());
    drop(edit);
    assert_eq!(session.ask(&mut ws, outcome)["state"], "denied");
}

#[test]
fn wrong_worker_disk_mismatch_and_update_during_replay_are_stale() {
    let (dir, mut ws) = project(SOURCE, "");
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let (edit, _) = session.propose(&mut ws);
    let (pending, _) = edit.prepare(&ws, GRANTS).unwrap();
    let (_, other) = edit.prepare(&ws, GRANTS).unwrap();
    assert!(pending.finish(other.run().unwrap()).is_err());
    let (pending, job) = edit.prepare(&ws, GRANTS).unwrap();
    let preview = pending.finish(job.run().unwrap()).unwrap();
    fs::write(dir.path().join(FILE), "independent edit").unwrap();
    let current = fs::read_to_string(dir.path().join(FILE)).unwrap();
    assert!(preview.approve(&ws, &current).is_err());
    let (pending, job) = edit.prepare(&ws, GRANTS).unwrap();
    ws.send(OWNER, OWNER, Data::map([("move", Data::Integer(1))]));
    let preview = pending.finish(job.run().unwrap()).unwrap();
    assert!(preview.approve(&ws, SOURCE).is_err());
    assert!(edit.prepare(&ws, GRANTS).is_err());
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), current);
}

#[test]
fn reject_unrelated_message_change_even_when_the_label_appears() {
    let source = SOURCE.replace(
        "{ select = at.path, root = root }",
        "{ select = at.path, root = root, extra = SIZE_MIN_WIDTH }",
    );
    assert_ne!(source, SOURCE);
    let (_dir, mut ws) = project(&source, "");
    let mut session = Session::open(&mut ws, offer(&source), true);
    let (edit, _) = session.propose(&mut ws);
    let (_, job) = edit.prepare(&ws, GRANTS).unwrap();
    assert!(matches!(
        job.run(),
        Err(moonframe_core::CaptureError::Unsupported)
    ));
}

#[test]
fn measured_width_supports_review_but_a_band_or_unknown_width_does_not() {
    for props in ["", "showSizes=false", "paneWidth=200"] {
        let (_dir, mut ws) = pane(SOURCE, "", props);
        let mut session = Session::open(&mut ws, offer(SOURCE), true);
        assert!(
            session
                .ask(&mut ws, session.request.clone())
                .get("error")
                .is_some()
        );
        assert!(session.queue.try_recv().is_err());
    }
    let (dir, mut ws) = pane(SOURCE, "", "");
    ws.send(
        OWNER,
        OWNER,
        Data::map([("pane", true.into()), ("width", Data::Integer(239))]),
    );
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let Some(undo) = session.publish(&dir, &mut ws, 220) else {
        return;
    };
    let mut different = target();
    different.id = "/sample/other.rs".into();
    let mut fresh = Session::pick(&mut ws, ThresholdMode::Undo(undo), true, different);
    assert_eq!(
        fresh.ask(&mut ws, fresh.request.clone())["error"]["code"],
        "denied"
    );
    assert!(fresh.queue.try_recv().is_err());
}

#[test]
fn racing_writer_wins_after_approval() {
    let (dir, mut ws) = project(SOURCE, "");
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let (edit, outcome) = session.propose(&mut ws);
    let (pending, job) = edit.prepare(&ws, GRANTS).unwrap();
    let preview = pending.finish(job.run().unwrap()).unwrap();
    let (patch, _) = preview.approve(&ws, SOURCE).unwrap();
    fs::write(dir.path().join(FILE), "independent edit").unwrap();
    let receipt =
        commit_reviewed(dir.path().canonicalize().unwrap(), "explorer", patch, || {}).unwrap();
    let result = receipt.recv_timeout(Duration::from_secs(5)).unwrap();
    if REVIEWED_WRITES {
        assert_eq!(result, Err(CommitError::Conflict));
        edit.conflict();
        assert_eq!(session.ask(&mut ws, outcome)["state"], "conflict");
    } else {
        assert_eq!(result, Err(CommitError::Unsupported));
        drop(edit);
        assert_unwritten(&session.ask(&mut ws, outcome));
    }
    assert_eq!(
        fs::read_to_string(dir.path().join(FILE)).unwrap(),
        "independent edit"
    );
}

#[test]
fn undo_rejects_source_with_an_intervening_edit() {
    let (dir, mut ws) = project(SOURCE, "");
    let mut session = Session::open(&mut ws, offer(SOURCE), true);
    let Some(undo) = session.publish(&dir, &mut ws, 220) else {
        return;
    };
    let path = dir.path().join(FILE);
    let changed = format!("{}\n-- new work", fs::read_to_string(&path).unwrap());
    fs::write(&path, &changed).unwrap();
    ws.reload();
    let mut fresh = Session::open(&mut ws, ThresholdMode::Undo(undo), true);
    assert_eq!(
        fresh.ask(&mut ws, fresh.request.clone())["error"]["code"],
        "stale"
    );
    assert!(fresh.queue.try_recv().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), changed);
}

#[test]
fn independent_module_can_hide_a_trailing_label_without_mount_or_publication() {
    const CARD: &str = r#"local MIN_PANE = 80
return mod {view=function()
    local decision = ui.width_decision {
        feature="deadline", public=true, constant="MIN_PANE", minimum=MIN_PANE, prop=90,
    }
    return ui.row {
        semantic={action="jobs.inspect", id="one"}, msg={inspect=true}, layout=decision,
        ui.text "Build", if decision.shown then ui.text "Friday" else nil,
    }
end}"#;
    const JOBS: CaptureGrant<'static> = CaptureGrant {
        owner: "jobs",
        inputs: &[],
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("mods/jobs")).unwrap();
    let file = root.join("mods/jobs/main.luau");
    fs::write(&file, CARD).unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod {view=function() return ui.mount "jobs" end}"#,
    )
    .unwrap();
    let mut ws = Workspace::open(root, false);
    let action = SemanticAction {
        action: "jobs.inspect".into(),
        id: "one".into(),
    };
    let intent = "Hide deadlines below 100 points";
    let site = ThresholdGrant::new("jobs", CARD, action.clone(), "deadline", "MIN_PANE", 80, &[
        ("q7", 100, intent),
    ])
    .unwrap();
    let (agent, client) = WindowAgent::new(JOBS);
    let (mut agent, queue) = agent
        .with_actions(ActionPermission::Read)
        .with_inspection()
        .with_threshold_proposals(ThresholdMode::Apply(site));
    agent.install(&mut ws, Arc::new(|| {}));
    let revision = ws.capture_pick_revision(JOBS.owner).unwrap();
    ws.finish_capture_pick_with_action(|_| Some((JOBS.owner.into(), Some((revision, action)))));
    let proposal = crate::window_agent::client::propose(intent, |input| {
        let reply = client.submit(input).unwrap();
        assert!(!agent.drain_live(&mut ws));
        reply.try_recv().unwrap()
    })
    .unwrap();
    assert_eq!(proposal.explanation["declared"]["layout"]["shown"], true);
    let edit = queue.try_recv().unwrap();
    let (pending, job) = edit.prepare(&ws, &[JOBS]).unwrap();
    let preview = pending.finish(job.run().unwrap()).unwrap();
    assert!(
        matches!(preview.view(),moonframe_core::Node::Stack(stack) if matches!(stack.children.as_slice(),[moonframe_core::Node::Text(text)] if text.text=="Build"))
    );
    let (patch, _) = preview.approve(&ws, CARD).unwrap();
    assert_eq!(
        patch.apply_to(CARD).unwrap(),
        CARD.replace(" = 80", " = 100")
    );
    assert_eq!(fs::read_to_string(file).unwrap(), CARD);
}
