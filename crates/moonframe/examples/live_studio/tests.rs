//! Exercise actual Luau actions, provider worker, window queue, checked
//! replay, disk commit and reload in a private app. No model or desktop.
use {
    crate::{
        host,
        matrix::{elements, options, sample},
        project, review,
        shell::{field, type_in},
    },
    moonframe_core::{
        Action, ActionPermission, ActionScope, Command, Direction, Node, SHELL, SemanticAction,
        Workspace,
    },
    moonframe_providers::{
        Event, Natives, Providers, from_json, to_json, window_agent::WindowAgent,
    },
    serde_json::{Value, json},
    std::{
        fs,
        sync::{
            Arc,
            mpsc::{self, Receiver},
        },
        time::{Duration, Instant},
    },
    tempfile::TempDir,
};

struct App {
    ws: Workspace,
    agent: WindowAgent,
    providers: Providers,
    events: Receiver<Option<Event>>,
    dir: TempDir,
}

fn row<'a>(node: &'a Node, id: &str) -> Option<&'a Node> {
    if node
        .semantic_action()
        .is_some_and(|s| s.action == "studio.select" && s.id == id)
    {
        return Some(node);
    }
    if let Node::Stack(stack) = node {
        return stack.children.iter().find_map(|child| row(child, id));
    }
    None
}

fn placement(node: &Node, detail: &str) -> Option<Direction> {
    if let Node::Stack(stack) = node {
        if stack
            .children
            .iter()
            .any(|child| matches!(child, Node::Text(t) if t.text == detail))
        {
            return Some(stack.direction);
        }
        return stack
            .children
            .iter()
            .find_map(|child| placement(child, detail));
    }
    None
}

impl App {
    fn open() -> Self {
        let dir = project::stage().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut ws = Workspace::open_for_window(root.as_path(), false, None, Default::default());
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let (mut agent, reviewer) = review::connect(root.clone());
        let (notify, events) = mpsc::channel();
        let wake = notify.clone();
        agent.install(
            &mut ws,
            Arc::new(move || {
                let _ = wake.send(None);
            }),
        );
        let native = host::Studio::new(reviewer, None);
        let mut natives = Natives::new();
        natives.insert("studio".into(), Arc::new(move || Box::new(native.clone())));
        let providers = Providers::start_wanting(
            root.as_path().into(),
            root.join("build"),
            Arc::new(move |event| {
                let _ = notify.send(Some(event));
            }),
            natives,
            ws.wanted_providers(),
        );
        let mut app = Self {
            ws,
            agent,
            providers,
            events,
            dir,
        };
        app.wait("ready");
        app
    }

    fn state(&self) -> Value {
        to_json(&self.ws.shell().state().unwrap().unwrap())
    }

    fn wait(&mut self, phase: &str) -> Value {
        let start = Instant::now();
        loop {
            match self
                .events
                .recv_timeout(Duration::from_secs(8).saturating_sub(start.elapsed()))
                .unwrap()
            {
                None => self.agent.drain(&self.ws),
                Some(Event::Failed { problem, .. }) => panic!("{problem:?}"),
                Some(Event::Published { provider, data }) => {
                    let response = to_json(&data);
                    self.ws.set_host(&provider, data);
                    assert_eq!(response["phase"], phase, "{response}");
                    assert!(self.ws.problems().is_empty(), "{:?}", self.ws.problems());
                    eprintln!("{phase} in {:?}", start.elapsed());
                    return response;
                },
                _ => {},
            }
        }
    }

    fn click(&mut self, name: &str, id: &str) {
        let scope = ActionScope {
            namespace: None,
            permission: ActionPermission::Operate,
        };
        let catalog = self.ws.view_actions(SHELL, scope).unwrap();
        let target = SemanticAction {
            action: format!("studio.{name}"),
            id: id.into(),
        };
        self.ws
            .invoke_action(SHELL, scope, &target, &catalog.revision)
            .unwrap_or_else(|err| panic!("{target:?} {err:?} {:?}", self.state()));
        assert!(self.ws.problems().is_empty(), "{:?}", self.ws.problems());
    }

    fn request(&mut self, op: &str, phase: &str) -> Value {
        self.click(op, self.state()["app"].as_str().unwrap());
        self.deliver(phase)
    }

    fn deliver(&mut self, phase: &str) -> Value {
        let mut outbox = self.ws.take_outbox();
        let (provider, from, data) = outbox.pop().unwrap();
        assert!(outbox.is_empty());
        self.providers.send(&provider, &from, data).unwrap();
        self.wait(phase)
    }

    fn check(&self, id: &str, detail: &str, expected: Option<Direction>) {
        let target = row(self.ws.shell().view().unwrap(), id).unwrap();
        assert_eq!(placement(target, detail), expected);
    }

    fn approve(&mut self, phase: &str) {
        self.request("approve", phase);
        self.ws.reload();
        assert!(self.ws.problems().is_empty(), "{:?}", self.ws.problems());
    }
}

#[test]
fn interactive_studio_keeps_new_work_across_both_undos() {
    let mut app = App::open();
    app.click("select", "main.rs");
    app.check("main.rs", "12 KB", None);
    let answer = app.request("why", "answer");
    assert!(answer["answer"].as_str().unwrap().contains("239"));
    app.click("width", "240");
    app.check("main.rs", "12 KB", Some(Direction::Row));
    app.click("width", "239");
    let preview = app.request("adapt", "preview");
    assert_eq!(preview["candidate"]["layout"], "adaptive");
    let label = sample(&app.ws, "proposed");
    assert_eq!(placement(&label, "12 KB"), Some(Direction::Column));
    app.click("theme", "light");
    assert!(app.state()["ticket"].is_null());
    let light = app.deliver("preview");
    assert_ne!(light["ticket"], preview["ticket"]);
    assert_ne!(light["sample"], preview["sample"]);
    app.click("playWidth", "320");
    app.deliver("preview");
    assert_eq!(
        placement(&sample(&app.ws, "proposed"), "12 KB"),
        Some(Direction::Row)
    );
    app.check("main.rs", "12 KB", None);
    app.approve("applied");
    app.check("main.rs", "12 KB", Some(Direction::Column));
    app.click("folder", "docs");
    app.click("folder", "tests");
    app.click("select", "docs/notes.txt");
    app.click("app", "inbox");
    app.click("select", "design");
    app.check("design", "10:42", None);
    app.request("adapt", "preview");
    app.approve("applied");
    app.check("design", "10:42", Some(Direction::Column));
    app.ws.send(
        SHELL,
        SHELL,
        from_json(&json!({"draft":true,"value":"A new idea"})).unwrap(),
    );
    let undo = app.request("undo", "preview");
    assert!(!undo["sample"].to_string().contains("A new idea"));
    app.click("playWidth", "180");
    let fresh = app.deliver("preview");
    assert_eq!(fresh["reverse"], true);
    assert_ne!(undo["ticket"], fresh["ticket"]);
    let proposed = sample(&app.ws, "proposed");
    app.approve("undone");
    assert_eq!(proposed, sample(&app.ws, "original"));
    app.check("design", "10:42", None);
    assert_eq!(app.state()["draft"], "A new idea");
    app.click("app", "files");
    app.check("docs/notes.txt", "2 KB", Some(Direction::Column));
    app.request("undo", "preview");
    app.approve("undone");
    app.check("docs/notes.txt", "2 KB", None);
    assert_eq!(app.state()["id"], "docs/notes.txt");
    assert_eq!(app.state()["open"]["docs"], true);
    assert_eq!(app.state()["open"]["tests"], true);
    app.check("tests/smoke.rs", "3 KB", None);
    for file in ["file-line", "message-line"] {
        let path = app.dir.path().join(format!("components/{file}.luau"));
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            crate::edit::Spec::default().source()
        );
    }
    app.click("app", "inbox");
    assert_eq!(app.state()["draft"], "A new idea");
}

#[test]
fn interactive_studio_decline_stale_width_and_disk_conflict() {
    let mut app = App::open();
    let path = app.dir.path().join("components/file-line.luau");
    let baseline = fs::read_to_string(&path).unwrap();
    app.click("select", "main.rs");
    app.click("layout", "below");
    app.request("preview", "preview");
    app.request("decline", "declined");
    assert_eq!(fs::read_to_string(&path).unwrap(), baseline);
    let old = app.request("adapt", "preview");
    app.click("width", "240");
    assert!(app.state()["ticket"].is_null());
    let msg =
        json!({"op":"approve","ticket":old["ticket"],"app":"files","width":239,"id":"main.rs"});
    app.providers
        .send("studio", SHELL, from_json(&msg).unwrap())
        .unwrap();
    app.wait("error");
    assert_eq!(fs::read_to_string(&path).unwrap(), baseline);
    app.request("adapt", "preview");
    let newer = format!("{baseline}\n-- concurrent edit\n");
    fs::write(&path, &newer).unwrap();
    app.request("approve", "error");
    assert_eq!(fs::read_to_string(path).unwrap(), newer);
}

#[test]
fn interactive_studio_requires_a_drawn_row_and_one_fresh_decision() {
    let mut app = App::open();
    app.click("select", "main.rs");
    let answer = app.request("why", "answer");
    assert!(
        answer["answer"]
            .as_str()
            .unwrap()
            .contains("main.luau line")
    );
    app.ws.send(
        SHELL,
        SHELL,
        from_json(&json!({"request":true,"value":"Before the title"})).unwrap(),
    );
    let preview = app.request("send", "preview");
    assert_eq!(preview["candidate"]["layout"], "before");
    app.approve("applied");
    app.check("main.rs", "12 KB", Some(Direction::Row));
    let replay =
        json!({"app":"files","id":"main.rs","width":239,"op":"approve","ticket":preview["ticket"]});
    app.providers
        .send("studio", SHELL, from_json(&replay).unwrap())
        .unwrap();
    app.wait("error");
    app.click("folder", "docs");
    app.click("select", "docs/notes.txt");
    let undo = app.request("undo", "preview");
    app.click("folder", "docs");
    assert_eq!(app.state()["opened"], "docs/notes.txt");
    assert_eq!(app.state()["id"], "");
    assert!(app.state()["ticket"].is_null());
    let stale = json!({"op":"approve", "app":"files", "id":"docs/notes.txt", "width":239, "ticket":undo["ticket"]});
    app.providers
        .send("studio", SHELL, from_json(&stale).unwrap())
        .unwrap();
    app.wait("error");
    app.check("main.rs", "12 KB", Some(Direction::Row));
    app.click("select", "main.rs");
    app.request("undo", "preview");
    app.approve("undone");
    app.check("main.rs", "12 KB", None);
}

// Capture each proposed label before the write, then replay the same
// controls on the reloaded original. Compare the entire passive sample.
#[test]
fn playground_matches_generated_rows_across_widths_and_themes() {
    for (name, id) in [("files", "main.rs"), ("inbox", "design")] {
        let mut app = App::open();
        if name == "inbox" {
            app.click("app", name);
        }
        app.click("select", id);
        let widths = options(&app.ws, "studio.playWidth");
        let themes = options(&app.ws, "studio.theme");
        assert!(widths.iter().any(|w| w == "239") && widths.iter().any(|w| w == "240"));
        assert!(themes.iter().any(|t| t == "light") && themes.iter().any(|t| t == "dark"));
        for layout in options(&app.ws, "studio.layout") {
            app.click("layout", &layout);
            if layout != "hidden" {
                app.click("tone", "accent");
                app.click("weight", "semibold");
                app.click("gap", "increase");
            }
            app.request("preview", "preview");
            let mut samples = Vec::new();
            for theme in &themes {
                app.click("theme", theme);
                app.deliver("preview");
                for width in &widths {
                    app.click("playWidth", width);
                    app.deliver("preview");
                    samples.push((theme, width, sample(&app.ws, "proposed")));
                }
            }
            app.approve("applied");
            for (theme, width, proposed) in samples {
                app.click("theme", theme);
                app.click("playWidth", width);
                assert_eq!(
                    sample(&app.ws, "original"),
                    proposed,
                    "{name} {layout} {theme} at {width}"
                );
            }
            assert!(app.ws.take_outbox().is_empty());
            eprintln!(
                "{name} {layout} checked and reloaded {} combinations",
                themes.len() * widths.len()
            );
        }
    }
}

#[test]
fn approval_rejects_a_changed_checked_sample_even_with_the_same_target() {
    let mut app = App::open();
    app.click("select", "main.rs");
    let path = app.dir.path().join("components/file-line.luau");
    let baseline = fs::read_to_string(&path).unwrap();
    app.request("adapt", "preview");
    // Change only the props passed into the generated component in the
    // playground. A duplicate layout drawn from the record would still
    // show 12 KB. The isolated component must return the supplied 13 KB.
    let playground = app.dir.path().join("components/playground.luau");
    let data = fs::read_to_string(&playground).unwrap();
    fs::write(
        playground,
        data.replace("detail = record.detail,", r#"detail = "13 KB","#),
    )
    .unwrap();
    app.ws.reload();
    let refused = app.request("approve", "error");
    assert_eq!(refused["answer"], "Sample changed. Preview again.");
    assert_eq!(fs::read_to_string(path).unwrap(), baseline);
    app.request("adapt", "preview");
    assert_eq!(
        placement(&sample(&app.ws, "proposed"), "13 KB"),
        Some(Direction::Column)
    );
    let proposed = sample(&app.ws, "proposed");
    app.approve("applied");
    assert_eq!(sample(&app.ws, "original"), proposed);
    app.check("main.rs", "12 KB", Some(Direction::Column));
}

#[test]
fn missing_ambiguous_and_unsafe_samples_issue_no_review() {
    let mut app = App::open();
    app.click("select", "main.rs");
    let path = app.dir.path().join("components/playground.luau");
    let source = fs::read_to_string(&path).unwrap();
    // Change only the staged sample. The editor elsewhere in the shell
    // remains valid, but the same node within the projection must fail.
    for (from, to, reason) in [
        ("studio-label", "different-label", "Missing"),
        (
            r#"gap = "none", label,"#,
            r#"gap = "none", ui.row { key = "studio-label", label },"#,
            "Unsupported",
        ),
        (
            r#"gap = "none", label,"#,
            r#"gap = "none", label, ui.input { multiline = true, value = "Private text" },"#,
            "Unsupported",
        ),
        (
            "title = record.title,",
            r#"title = string.rep("x", 257),"#,
            "Unsupported sample",
        ),
    ] {
        let changed = source.replace(from, to);
        assert_ne!(source, changed);
        fs::write(&path, changed).unwrap();
        app.ws.reload();
        let error = app.request("adapt", "error");
        assert!(
            error["answer"].as_str().unwrap().contains(reason),
            "{error}"
        );
        assert!(error["ticket"].is_null() && error["sample"].is_null());
        assert!(!error.to_string().contains("Private text"));
        assert!(app.state()["ticket"].is_null());
    }
}

// Drive the host-only start topic and malformed-result controls. Valid
// hits go through the same revision-bound completion as the renderers.
fn inspect_event(app: &mut App, value: Value) {
    app.ws
        .app_topic("inspect", SHELL, from_json(&value).unwrap());
    assert!(app.ws.problems().is_empty(), "{:?}", app.ws.problems());
    assert!(app.ws.take_outbox().is_empty());
    assert!(!app.state().to_string().contains("report-canary"));
}

fn begin_inspect(app: &mut App) {
    let button = elements(&app.ws)
        .into_iter()
        .find(|node| matches!(node, Node::Button(b) if b.label == "Inspect row"))
        .unwrap();
    assert!(
        matches!(button, Node::Button(b) if !b.disabled && b.action == Some(Action::Command(Command::InspectLayout)))
    );
    assert!(button.semantic_action().is_none());
    inspect_event(app, json!({"asker":SHELL, "picking":true}));
    assert_eq!(app.state()["inspecting"], true);
}

fn completion(id: &str) -> Value {
    json!({"asker":SHELL,"mod":SHELL,"picking":false,"picked":true,
        "target":{"action":"studio.select","id":id}})
}

fn layout_hit(app: &App, id: &str) -> (String, SemanticAction) {
    let target = row(app.ws.shell().view().unwrap(), id)
        .and_then(Node::semantic_action)
        .unwrap()
        .clone();
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Read,
    };
    let hit = app.ws.query_action(SHELL, scope, &target).unwrap();
    (hit.revision, target)
}

fn inspect_row(app: &mut App, id: &str) {
    begin_inspect(app);
    let hit = layout_hit(app, id);
    app.ws.finish_layout_pick(SHELL, Some((SHELL, &hit)));
    assert!(app.ws.problems().is_empty(), "{:?}", app.ws.problems());
    assert!(app.ws.take_outbox().is_empty());
    assert_eq!(app.state()["id"], id);
    assert!(app.state()["inspecting"].is_null());
}

fn assert_reader(app: &App, draft: &str) {
    let state = app.state();
    assert_eq!(state["opened"], "design");
    assert_eq!(state["id"], "release");
    assert_eq!(state["draft"], draft);
    assert_eq!(state["drafts"]["design"], draft);
    assert_eq!(field(&app.ws, "draft").value.as_deref(), Some(draft));
    let nodes = elements(&app.ws);
    for text in ["Open Map legend", "Inspecting Friday release", "Mira Chen"] {
        assert!(
            nodes
                .iter()
                .any(|n| matches!(n, Node::Text(t) if t.text == text)),
            "{text}"
        );
    }
    let root = app.ws.shell().view().unwrap();
    for (id, selected) in [("design", true), ("release", false)] {
        assert!(
            matches!(row(root, id), Some(Node::Stack(s)) if s.selected == selected),
            "{id}"
        );
    }
}

#[test]
fn inspecting_another_thread_keeps_the_open_reader_through_apply_and_undo() {
    let mut app = App::open();
    let path = app.dir.path().join("components/message-line.luau");
    let baseline = fs::read_to_string(&path).unwrap();
    app.click("app", "inbox");
    app.click("select", "design");
    type_in(&mut app.ws, "draft", "Synthetic draft");
    inspect_row(&mut app, "release");
    assert_reader(&app, "Synthetic draft");
    app.click("why", "inbox");
    let outbox = app.ws.take_outbox();
    let [(provider, from, data)] = outbox.as_slice() else {
        panic!("expected one request")
    };
    assert_eq!(
        to_json(data),
        json!({"app":"inbox","id":"release","width":239,
        "op":"ask","request":"Why did the message time disappear?"})
    );
    app.providers.send(provider, from, data.clone()).unwrap();
    let answer = app.wait("answer");
    assert!(answer["answer"].as_str().unwrap().contains("239"));
    let first = app.request("adapt", "preview");
    assert!(!first.to_string().contains("Synthetic draft"));
    assert_eq!(
        placement(&sample(&app.ws, "proposed"), "09:35"),
        Some(Direction::Column)
    );
    assert_reader(&app, "Synthetic draft");
    app.request("decline", "declined");
    assert_eq!(fs::read_to_string(&path).unwrap(), baseline);
    assert_reader(&app, "Synthetic draft");
    let next = app.request("adapt", "preview");
    assert_ne!(first["ticket"], next["ticket"]);
    app.click("playWidth", "240");
    let wide = app.deliver("preview");
    assert_ne!(next["ticket"], wide["ticket"]);
    assert_eq!(
        placement(&sample(&app.ws, "proposed"), "09:35"),
        Some(Direction::Row)
    );
    app.click("playWidth", "239");
    app.deliver("preview");
    app.approve("applied");
    assert_reader(&app, "Synthetic draft");
    app.check("release", "09:35", Some(Direction::Column));
    type_in(&mut app.ws, "draft", "Newer work");
    app.request("undo", "preview");
    app.click("theme", "light");
    assert_eq!(app.deliver("preview")["reverse"], true);
    assert_reader(&app, "Newer work");
    app.approve("undone");
    assert_reader(&app, "Newer work");
    app.check("release", "09:35", None);
    assert_eq!(fs::read_to_string(&path).unwrap(), baseline);
    app.click("app", "files");
    app.click("app", "inbox");
    assert_eq!(app.state()["opened"], "design");
    assert_eq!(app.state()["id"], "design");
    assert_eq!(app.state()["draft"], "Newer work");
    app.click("select", "release");
    assert_eq!(app.state()["opened"], "release");
    assert_eq!(app.state()["draft"], "");
    app.click("select", "design");
    assert_eq!(app.state()["draft"], "Newer work");
    eprintln!(
        "reader preserved through inspect, why, reject, sample, apply, updated draft, undo and reopen"
    );
}

#[test]
fn inspection_requires_an_active_same_shell_visible_row_and_expires_old_reviews() {
    let mut app = App::open();
    app.click("select", "main.rs");
    inspect_event(&mut app, completion("README.md"));
    assert_eq!(app.state()["id"], "main.rs");
    for (key, value) in [
        ("picked", json!(false)),
        ("mod", json!("other")),
        ("target", json!({"action":"studio.folder","id":"README.md"})),
        ("target", json!({"action":"studio.select","id":"docs"})),
        (
            "target",
            json!({"action":"studio.select","id":"docs/notes.txt"}),
        ),
        ("target", json!({"action":"studio.select","id":"unknown"})),
        ("target", json!({"action":"studio.select","id":false})),
        ("target", Value::Null),
    ] {
        begin_inspect(&mut app);
        let mut event = completion("README.md");
        event[key] = value;
        event["report"] = json!("report-canary");
        inspect_event(&mut app, event);
        assert_eq!(app.state()["id"], "main.rs");
        assert_eq!(app.state()["opened"], "main.rs");
        assert!(app.state()["notice"].is_string());
        assert!(app.state()["inspecting"].is_null());
    }
    begin_inspect(&mut app);
    let mut foreign = completion("README.md");
    foreign["asker"] = json!("other");
    inspect_event(&mut app, foreign);
    assert_eq!(app.state()["id"], "main.rs");
    let stale = layout_hit(&app, "README.md");
    app.click("width", "240");
    begin_inspect(&mut app);
    app.ws.finish_layout_pick(SHELL, Some((SHELL, &stale)));
    assert!(app.state()["notice"].is_string());
    assert_eq!(app.state()["id"], "main.rs");
    let preview = app.request("adapt", "preview");
    begin_inspect(&mut app);
    app.ws.finish_layout_pick(SHELL, None);
    assert_eq!(app.state()["ticket"], preview["ticket"]);
    inspect_row(&mut app, "README.md");
    assert!(app.state()["ticket"].is_null());
    assert_eq!(app.state()["opened"], "main.rs");
    inspect_row(&mut app, "main.rs");
    let old =
        json!({"op":"approve","app":"files","id":"main.rs","width":240,"ticket":preview["ticket"]});
    app.providers
        .send("studio", SHELL, from_json(&old).unwrap())
        .unwrap();
    app.wait("error");
    inspect_row(&mut app, "README.md");
    app.request("adapt", "preview");
    type_in(&mut app.ws, "filter", "main");
    assert_eq!(app.state()["id"], "");
    assert_eq!(app.state()["opened"], "main.rs");
    assert!(app.state()["ticket"].is_null());
    begin_inspect(&mut app);
    inspect_event(&mut app, completion("README.md"));
    assert_eq!(app.state()["id"], "");
    type_in(&mut app.ws, "filter", "notes");
    inspect_row(&mut app, "docs/notes.txt");
    assert_eq!(app.state()["opened"], "main.rs");
    assert!(app.state()["open"]["docs"].is_null());
}
