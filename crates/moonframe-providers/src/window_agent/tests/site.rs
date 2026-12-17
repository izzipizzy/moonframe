#[path = "../../../../moonframe/src/e2e/palette_site.rs"]
mod fixture;
mod intent;

use {
    crate::window_agent::{
        AgentClient, SiteMode, WindowAgent,
        proposal::site::{SiteEdit, SiteField, SiteGrant},
    },
    fixture::{FILE, LINE, NAME, OWNER, SOURCE, project, target},
    moonframe_core::{ActionPermission, CaptureError, CaptureGrant, Data, SHELL, Workspace},
    serde_json::{Value, json},
    std::{
        fs,
        sync::{Arc, mpsc::Receiver},
    },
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

struct Session {
    agent: WindowAgent,
    client: AgentClient,
    queue: Receiver<SiteEdit>,
    revision: String,
}

fn label(source: &str) -> SiteGrant {
    SiteGrant::new(
        NAME,
        source,
        target(),
        "submit_label",
        SiteField::Label,
        LINE,
        &[("schedule", "Schedule job")],
    )
    .unwrap()
}

impl Session {
    fn open(ws: &mut Workspace, mode: SiteMode, inspect: bool) -> Self {
        let (agent, client) = WindowAgent::new(GRANT);
        let (agent, queue) = agent.with_site_proposals(mode);
        let mut agent = agent.with_actions(ActionPermission::Read);
        if inspect {
            agent = agent.with_inspection();
        }
        agent.install(ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(OWNER).unwrap();
        ws.finish_capture_pick_with_action(|_| {
            Some((OWNER.into(), Some((revision.clone(), target()))))
        });
        Self {
            agent,
            client,
            queue,
            revision,
        }
    }

    fn proposal(&self) -> Value {
        json!({"method":"propose_site","owner":OWNER,"action":"jobs.submit","id":"build","revision":self.revision,"change":"schedule"})
    }

    fn ask(&mut self, ws: &mut Workspace, input: Value) -> Value {
        let before = ws.views_run();
        let reply = self.client.submit(input.clone()).unwrap();
        assert!(!self.agent.drain_live(ws));
        assert_eq!(ws.views_run(), before);
        let reply = reply.try_recv().unwrap();
        for private in [
            "Queue task",
            "Schedule job",
            "Launch build",
            "Pending ",
            "Private project",
            ".luau",
            "ui.text",
            "source_line",
        ] {
            assert!(!reply.to_string().contains(private));
        }
        eprintln!("site-request {} {}", input["method"], reply);
        reply
    }
}

#[test]
fn reject_unsafe_or_ambiguous_grants() {
    let make = |src: &str, line: &str, choices: &[(&str, &str)]| {
        SiteGrant::new(
            NAME,
            src,
            target(),
            "submit_label",
            SiteField::Label,
            line,
            choices,
        )
    };
    for value in [
        "",
        "Queue task",
        "x\";error(1)",
        "a\\n",
        "a\nb",
        "\u{202e}x",
        "    ",
        &"a".repeat(97),
    ] {
        assert!(make(SOURCE, LINE, &[("schedule", value)]).is_err());
    }
    assert!(make(SOURCE, LINE, &[("same", "One"), ("same", "Two")]).is_err());
    assert!(make(SOURCE, LINE, &[("../invalid", "One")]).is_err());
    assert!(make(SOURCE, "missing", &[("ok", "One")]).is_err());
    assert!(make(&format!("{SOURCE}\n{LINE}"), LINE, &[("ok", "One")]).is_err());
    assert!(
        make(
            SOURCE,
            "ui.text { \"Pending \" .. state.count, weight = \"normal\" },",
            &[("ok", "One")]
        )
        .is_err()
    );
}

#[test]
fn proposal_is_bound_to_current_pick_exact_source_grants_and_closed_choice_set() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    for (grant, inspect, code) in [
        (label(SOURCE), false, "unauthorized"),
        (label(&format!("{SOURCE}\n")), true, "stale"),
        (
            SiteGrant::new(
                NAME,
                SOURCE,
                moonframe_core::SemanticAction {
                    action: "other".into(),
                    id: "build".into(),
                },
                "title",
                SiteField::Label,
                LINE,
                &[("schedule", "Schedule job")],
            )
            .unwrap(),
            true,
            "denied",
        ),
    ] {
        let mut session = Session::open(&mut ws, SiteMode::Apply(grant), inspect);
        let schema = session.ask(&mut ws, json!({"method":"describe"}));
        assert_eq!(schema.get("edit_site").is_some(), inspect);
        assert_eq!(
            session.ask(&mut ws, session.proposal())["error"]["code"],
            code
        );
        assert!(session.queue.try_recv().is_err());
    }
    let mut session = Session::open(&mut ws, SiteMode::Apply(label(SOURCE)), true);
    for key in ["source", "path", "range", "allow", "site", "approve"] {
        let mut input = session.proposal();
        input[key] = json!("invalid");
        assert_eq!(session.client.submit(input).unwrap_err(), "invalid_request");
    }
    for (key, value, code) in [
        ("id", "other", "denied"),
        ("action", "other", "denied"),
        ("owner", SHELL, "unauthorized"),
        ("change", "x\";error(1)", "unsupported"),
        ("change", "other", "unsupported"),
        ("revision", "other", "stale"),
        ("method", "propose", "unauthorized"),
    ] {
        let mut input = session.proposal();
        input[key] = json!(value);
        assert_eq!(session.ask(&mut ws, input)["error"]["code"], code);
    }
    ws.send(
        OWNER,
        OWNER,
        Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
    );
    assert_eq!(
        session.ask(&mut ws, session.proposal())["error"]["code"],
        "stale"
    );
    assert!(session.queue.try_recv().is_err());
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), SOURCE);
}

#[test]
fn weight_is_a_distinct_site_and_undo_needs_a_fresh_pick() {
    let line = r#"ui.text { props.id, weight = "normal" },"#;
    let source = SOURCE.replace(LINE, line);
    let dir = project(&source);
    let mut ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    let site = SiteGrant::new(
        NAME,
        &source,
        target(),
        "emphasis",
        SiteField::Weight,
        line,
        &[("strong", "bold")],
    )
    .unwrap();
    let mut session = Session::open(&mut ws, SiteMode::Apply(site), true);
    let mut input = session.proposal();
    input["change"] = json!("strong");
    let ack = session.ask(&mut ws, input.clone());
    assert_eq!(ack["proposed"], true);
    assert_eq!(session.ask(&mut ws, input)["error"]["code"], "unauthorized");
    let edit = session.queue.try_recv().unwrap();
    let captures = edit.capture(&ws, PEERS).unwrap();
    let (pending, job) = captures.prepare(&ws).unwrap();
    let result = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    let (patch, undo) = pending
        .finish(result)
        .unwrap()
        .approve(&ws, &source)
        .unwrap();
    let applied = patch.apply_to(&source).unwrap();
    assert_eq!(
        applied,
        source.replace(
            "props.id, weight = \"normal\"",
            "props.id, weight = \"bold\""
        )
    );
    fs::write(dir.path().join(FILE), &applied).unwrap();
    let written = edit.written().unwrap();
    ws.reload();
    let _loaded = written.loaded(&ws, PEERS).unwrap();
    let outcome = session.ask(
        &mut ws,
        json!({"method":"outcome","proposal":ack["proposal"],"revision":ack["revision"]}),
    );
    assert_eq!(outcome["state"], "loaded");
    assert!(outcome.get("confirmation").is_none());
    let mut fresh = Session::open(&mut ws, SiteMode::Undo(undo.unwrap()), true);
    let description = fresh.ask(&mut ws, json!({"method":"describe"}));
    assert_eq!(
        description["edit_site"],
        json!({
            "method":"propose_site_undo", "mode":"undo", "site":"emphasis", "field":"weight"
        })
    );
    let mut undo = fresh.proposal();
    undo["method"] = json!("propose_site_undo");
    assert_eq!(
        fresh.client.submit(undo.clone()).unwrap_err(),
        "invalid_request"
    );
    undo.as_object_mut().unwrap().remove("change");
    undo["revision"] = ack["revision"].clone();
    assert_eq!(fresh.ask(&mut ws, undo.clone())["error"]["code"], "stale");
    undo["revision"] = json!(fresh.revision);
    assert_eq!(fresh.ask(&mut ws, undo)["proposed"], true);
    let edit = fresh.queue.try_recv().unwrap();
    let captures = edit.capture(&ws, PEERS).unwrap();
    let (patch, next) = captures
        .preview(&ws)
        .unwrap()
        .approve(&ws, &applied)
        .unwrap();
    assert!(next.is_none());
    assert_eq!(patch.apply_to(&applied).unwrap(), source);
}

#[test]
fn a_literal_outside_the_picked_action_or_rendered_twice_cannot_pass_review() {
    for (source, line) in [
        (SOURCE.to_owned(), r#"ui.text "Private project","#),
        (
            SOURCE.replace(
                LINE,
                &format!("ui.row {{ msg = {{ private = true }},\n{LINE}\n}},"),
            ),
            LINE,
        ),
        (
            SOURCE
                .replace(
                    "return ui.column {",
                    r#"local function label()
            return ui.text { "Queue task" }
        end
        return ui.column {"#,
                )
                .replace(LINE, "label(), label(),"),
            r#"return ui.text { "Queue task" }"#,
        ),
    ] {
        let dir = project(&source);
        let mut ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
        let site = SiteGrant::new(NAME, &source, target(), "label", SiteField::Label, line, &[
            ("schedule", "Schedule job"),
        ])
        .unwrap();
        let mut session = Session::open(&mut ws, SiteMode::Apply(site), true);
        assert_eq!(session.ask(&mut ws, session.proposal())["proposed"], true);
        let edit = session.queue.try_recv().unwrap();
        let captures = edit.capture(&ws, PEERS).unwrap();
        assert_eq!(captures.preview(&ws).err(), Some(CaptureError::Unsupported));
    }
}

#[test]
fn approval_cannot_follow_a_click_during_site_replay() {
    let dir = project(SOURCE);
    let mut ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    let mut session = Session::open(&mut ws, SiteMode::Apply(label(SOURCE)), true);
    let ack = session.ask(&mut ws, session.proposal());
    assert_eq!(ack["proposed"], true);
    let edit = session.queue.try_recv().unwrap();
    let captures = edit.capture(&ws, PEERS).unwrap();
    let (pending, job) = captures.prepare(&ws).unwrap();
    ws.send(
        OWNER,
        OWNER,
        Data::map([("action", "jobs.submit".into()), ("id", "build".into())]),
    );
    let result = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    let preview = pending.finish(result).unwrap();
    assert_eq!(
        preview.approve(&ws, SOURCE).err(),
        Some(CaptureError::Stale)
    );
    edit.conflict();
    let reply = session.ask(
        &mut ws,
        json!({"method":"outcome","proposal":ack["proposal"],"revision":ack["revision"]}),
    );
    assert_eq!(reply, json!({"error":{"code":"stale"}}));
    assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), SOURCE);
}

#[test]
fn ungranted_demo_consumer_blocks_the_entire_review() {
    let source = SOURCE.replace(
        "return component {",
        r#"return component {
        example = { id = "sample" },"#,
    );
    let dir = project(&source);
    let mut ws = Workspace::open(dir.path(), false);
    ws.show_demos(false);
    let mut session = Session::open(&mut ws, SiteMode::Apply(label(&source)), true);
    assert_eq!(session.ask(&mut ws, session.proposal())["proposed"], true);
    let edit = session.queue.try_recv().unwrap();
    assert_eq!(edit.capture(&ws, PEERS).err(), Some(CaptureError::Denied));
}
