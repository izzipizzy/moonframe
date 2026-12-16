//! Rune mod window and shipped Source editor. The test holds the event-loop
//! callbacks so input can race a real file worker's completed write.
use {
    crate::{
        AgentClient, EditPermission, Moonframe, Ui, WindowAgent, on_key, poll,
        tests::{FRAME, click_at, rect_of, settle, shows},
        view,
    },
    moonframe_core::{ActionPermission, AppLayer, CaptureGrant, DEVTOOLS, Roots},
    rune::{Env, Key, KeyEvent, Mods, Runtime, Tx},
    serde_json::{Value, json},
    std::{
        fs,
        path::Path,
        sync::mpsc,
        time::{Duration, Instant},
    },
    tempfile::TempDir,
};

// keep-sorted start
mod reload;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod review;
// keep-sorted end

const ORIGINAL: &str = "return mod {view=function() return ui.text 'private original' end}";
const FIRST: &str = "return mod {view=function() return ui.text 'private first' end}";
const NEXT: &str = "return mod {view=function() return ui.text 'private next' end}";

const DEVTOOLS_SOURCE: &str = include_str!("../../../../app/mods/devtools/main.luau");
const HINT: &str = "saves, and the window reloads";
const REVIEWED: &str = "saves and reloads this window";

enum Session {
    Inspect,
    ReviewHint,
}

type Drain = fn(&mut Ui, &mut Tx) -> bool;
struct Inspector {
    client: AgentClient,
    wakes: mpsc::Receiver<Drain>,
    files: mpsc::Receiver<Drain>,
    query: Value,
}

impl Inspector {
    fn attach(main: &mut Ui, session: &Session, files: mpsc::Receiver<Drain>) -> Self {
        Self::configured(main, files, |agent| match session {
            Session::Inspect => agent,
            Session::ReviewHint => {
                assert_eq!(DEVTOOLS_SOURCE.matches(HINT).count(), 1);
                agent.with_edit(
                    DEVTOOLS_SOURCE,
                    DEVTOOLS_SOURCE.replace(HINT, REVIEWED),
                    EditPermission::ApplyUndoAndRecover,
                )
            },
        })
    }

    fn configured(
        main: &mut Ui,
        files: mpsc::Receiver<Drain>,
        configure: impl FnOnce(WindowAgent) -> WindowAgent,
    ) -> Self {
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: DEVTOOLS,
            inputs: &[],
        });
        let agent = agent.with_actions(ActionPermission::Read).with_inspection();
        Moonframe::new("save")
            .window_agent(configure(agent))
            .configure_capture(main);
        let (post, wakes) = mpsc::channel();
        main.install_agent(move |wake| post.send(wake).unwrap());
        Self {
            client,
            wakes,
            files,
            query: Value::Null,
        }
    }

    fn pick(&mut self, main: &mut Runtime<Ui>) {
        main.state
            .workspace_mut()
            .finish_capture_pick(|_| Some(DEVTOOLS.into()));
        let catalog = self.ask(main, json!({"method":"actions"}));
        assert_eq!(catalog["owner"], DEVTOOLS, "{catalog}");
        assert_eq!(catalog["permission"], "read");
        let targets: Vec<_> = catalog["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| {
                item["disabled"] == true && item["supported"] == true && item["ambiguous"] == false
            })
            .collect();
        let [save] = targets.as_slice() else {
            panic!("expected one disabled target: {catalog}")
        };
        assert_eq!(save["action"], "devtools.save");
        assert_eq!(save["id"], "source");
        self.query = json!({"method":"query","owner":catalog["owner"],"action":save["action"],"id":save["id"]});
    }

    fn completion(&self) -> Drain {
        self.files.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn save(&self, main: &mut Runtime<Ui>, file: &Path, expected: &str) -> Drain {
        settle(main);
        let done = self.completion();
        assert_eq!(fs::read_to_string(file).unwrap(), expected);
        done
    }

    fn idle(&self, main: &mut Runtime<Ui>) {
        assert!(main.state.workspace_mut().take_requests().is_empty());
        assert!(self.files.try_recv().is_err());
    }

    fn ask(&self, main: &mut Runtime<Ui>, request: Value) -> Value {
        let reply = self.client.submit(request).unwrap();
        let redraw = main.update_if(self.wakes.try_recv().unwrap());
        let answer = reply.try_recv().unwrap();
        assert_eq!(
            redraw,
            answer["applied"] == true || answer["recovered"] == true
        );
        for secret in ["private", "main.luau", "return mod", HINT, REVIEWED] {
            assert!(!answer.to_string().contains(secret));
        }
        answer
    }

    fn check(&self, main: &mut Runtime<Ui>, side: &Runtime<Ui>, reason: &str) -> Value {
        let enabled = reason == "dirty";
        let button = side
            .elements()
            .into_iter()
            .find(|e| e.label.as_deref() == Some("Save"))
            .unwrap();
        assert_eq!(button.rect, button.visible);
        // The opacity spring can still be approaching its target.
        let target = if enabled {
            1.0
        } else {
            0.5
        };
        assert!(
            (button.opacity - target).abs() < 0.01,
            "{reason}: {}",
            button.opacity
        );
        let mut request = self.query.clone();
        let snapshot = self.ask(main, request.clone());
        assert_eq!(snapshot["item"]["disabled"], !enabled, "{snapshot}");
        assert!(!snapshot.to_string().contains("reason"));
        request["revision"] = snapshot["revision"].clone();
        request["method"] = json!("explain");
        let report = self.ask(main, request.clone());
        assert_eq!(report["observed"]["disabled"], !enabled, "{report}");
        let action = &report["declared"]["action"];
        assert_eq!(action["reason"], reason);
        assert_eq!(action["enabled"], enabled);
        assert_eq!(action["effects"], json!(["write", "reload"]));
        if enabled {
            request["method"] = json!("invoke");
            assert_eq!(self.ask(main, request)["error"]["code"], "unauthorized");
        }
        snapshot["revision"].clone()
    }
}

fn click(window: &mut Runtime<Ui>, label: &str) {
    let rect = rect_of(window, |element| element.text.as_deref() == Some(label));
    click_at(window, rect);
}

fn shortcut(letter: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(letter),
        mods: Mods {
            cmd: true,
            logo: cfg!(target_os = "macos"),
            ctrl: !cfg!(target_os = "macos"),
            ..Mods::default()
        },
    }
}

fn command(window: &mut Runtime<Ui>, letter: char) {
    window.key(shortcut(letter));
    settle(window);
}

fn editor(window: &Runtime<Ui>, expected: &str) {
    let fields = window.state.fields.borrow();
    assert_eq!(fields["devtools:devtools-source"].edit.text, expected);
    let field = window
        .elements()
        .into_iter()
        .find(|el| el.role == "textbox")
        .unwrap();
    assert_eq!(field.text.as_deref(), Some(expected));
    assert!(field.visible[2] > 0. && field.visible[3] > 0.);
}

fn replace(window: &mut Runtime<Ui>, text: &str) {
    command(window, 'a');
    window.key(KeyEvent {
        key: Key::Text(text.into()),
        mods: Mods::default(),
    });
    settle(window);
    editor(window, text);
    assert!(shows(window, "● Unsaved"));
}

fn deliver(main: &mut Runtime<Ui>, side: &mut Runtime<Ui>, done: Drain) {
    assert!(main.update_if(done));
    settle(main);
    settle(side);
}

fn reload(main: &mut Runtime<Ui>, side: &mut Runtime<Ui>, expected: &str) {
    main.update(|ui, _| {
        ui.workspace_mut().reload();
        ui.changed_workspace();
    });
    settle(main);
    settle(side);
    assert!(shows(main, expected));
}

fn open_pending(project: &TempDir) -> (Runtime<Ui>, Runtime<Ui>, mpsc::Receiver<Drain>) {
    let toolbox = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    let (post, files) = mpsc::channel();
    let (main, side) = open_project(project, &toolbox, move |drain| post.send(drain).unwrap());
    (main, side, files)
}

fn open_project(
    project: &TempDir,
    toolbox: &Path,
    post: impl Fn(Drain) + Send + 'static,
) -> (Runtime<Ui>, Runtime<Ui>) {
    let roots = Roots::bundled(toolbox.to_owned(), vec![], AppLayer {
        path: project.path().into(),
        keep: vec![DEVTOOLS.into()],
    });
    let mut ui = Ui::open(roots, None);
    Moonframe::new("save")
        .devtools_source(project.path())
        .configure_source_files(&mut ui, post);
    let mut side = Runtime::new(
        Ui::for_window(&ui, DEVTOOLS),
        view,
        (1080., 720.),
        Env::new(true, 1.),
    );
    side.on_key = Some(on_key);
    side.poll = Some(poll);
    let mut main = Runtime::new(ui, view, (800., 600.), Env::new(true, 1.));
    main.poll = Some(poll);
    settle(&mut main);
    assert!(shows(&main, "private original"));
    settle(&mut side);
    click(&mut side, "Source");
    main.update(|ui, _| ui.inspect_for(DEVTOOLS));
    settle(&mut main);
    click(&mut main, "private original");
    settle(&mut side);
    assert!(
        shows(&side, "Save"),
        "{:?}",
        main.state.workspace().problems()
    );
    (main, side)
}

fn open_source(project: &TempDir, session: Session) -> (Runtime<Ui>, Runtime<Ui>, Inspector) {
    fs::write(project.path().join("main.luau"), ORIGINAL).unwrap();
    let (mut main, mut side, files) = open_pending(project);
    let mut inspector = Inspector::attach(&mut main.state, &session, files);
    if matches!(session, Session::Inspect) {
        inspector.pick(&mut main);
        inspector.check(&mut main, &side, "no_text");
    }
    click(&mut side, "Save");
    deliver(&mut main, &mut side, inspector.completion());
    editor(&side, ORIGINAL);
    if matches!(session, Session::ReviewHint) {
        inspector.pick(&mut main);
    }
    inspector.check(&mut main, &side, "clean");
    (main, side, inspector)
}

fn focus(side: &mut Runtime<Ui>) {
    let field = rect_of(side, |el| el.role == "textbox");
    click_at(side, field);
    assert!(
        side.elements()
            .iter()
            .any(|el| el.role == "textbox" && el.focused)
    );
}

#[test]
fn source_shortcut_and_button_preserve_newer_input() {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("main.luau");
    let (mut main, mut side, inspector) = open_source(&project, Session::Inspect);
    click(&mut side, "Save");
    focus(&mut side);
    command(&mut side, 's');
    inspector.idle(&mut main);

    let clean = inspector.check(&mut main, &side, "clean");
    replace(&mut side, FIRST);
    assert_ne!(inspector.check(&mut main, &side, "dirty"), clean);
    command(&mut side, 's');
    inspector.check(&mut main, &side, "saving");
    let saved = inspector.save(&mut main, &file, FIRST);
    replace(&mut side, NEXT);
    inspector.check(&mut main, &side, "saving");
    command(&mut side, 's');
    click(&mut side, "Save");
    inspector.idle(&mut main);
    deliver(&mut main, &mut side, saved);
    editor(&side, NEXT);
    inspector.check(&mut main, &side, "dirty");
    reload(&mut main, &mut side, "private first");
    editor(&side, NEXT);
    inspector.check(&mut main, &side, "dirty");

    click(&mut side, "Save");
    inspector.check(&mut main, &side, "saving");
    let saved = inspector.save(&mut main, &file, NEXT);
    deliver(&mut main, &mut side, saved);
    inspector.check(&mut main, &side, "clean");
    reload(&mut main, &mut side, "private next");
    editor(&side, NEXT);
    inspector.check(&mut main, &side, "clean");
    inspector.idle(&mut main);
}

#[test]
#[ignore = "headless Rune input costs, see plans/save-rune.md"]
fn key_to_dirty_frame() {
    let project = tempfile::tempdir().unwrap();
    let (mut main, mut side, inspector) = open_source(&project, Session::Inspect);
    focus(&mut side);
    println!("\nsample,key_ns,frame_ns,total_ns");
    for i in 0..20 {
        let event = KeyEvent {
            key: Key::Text("x".into()),
            mods: Mods::default(),
        };
        let start = Instant::now();
        side.key(event);
        let key = start.elapsed().as_nanos();
        side.frame(FRAME);
        let total = start.elapsed().as_nanos();
        assert!(shows(&side, "● Unsaved"));
        settle(&mut side);
        inspector.check(&mut main, &side, "dirty");
        if i >= 4 {
            println!("{},{key},{},{total}", i - 4, total - key);
        }
        side.key(KeyEvent {
            key: Key::Backspace,
            mods: Mods::default(),
        });
        settle(&mut side);
        editor(&side, ORIGINAL);
        inspector.check(&mut main, &side, "clean");
    }
}

#[test]
fn recover_hint_then_save_the_draft_in_one_session() {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("main.luau");
    let (mut main, mut side, inspector) = open_source(&project, Session::ReviewHint);
    let edit = |main: &mut Runtime<Ui>, method: &str, ticket: &Value| {
        inspector.ask(
            main,
            json!({"method":method, "revision":ticket["revision"]}),
        )
    };
    let ready = inspector.ask(&mut main, json!({"method":"status"}));
    assert_eq!(
        ready["revision"],
        inspector.check(&mut main, &side, "clean")
    );
    let preview = edit(&mut main, "preview", &ready);
    assert_eq!(preview["changed_texts"], 1, "{preview}");
    assert!(shows(&side, HINT) && !shows(&side, REVIEWED));
    let applied = edit(&mut main, "apply", &preview);
    assert_eq!(applied["applied"], true, "{applied}");
    settle(&mut side);
    assert!(shows(&side, REVIEWED) && !shows(&side, HINT));
    assert_eq!(
        applied["revision"],
        inspector.check(&mut main, &side, "clean")
    );

    focus(&mut side);
    replace(&mut side, NEXT);
    let dirty = inspector.check(&mut main, &side, "dirty");
    assert_ne!(dirty, applied["revision"]);
    assert_eq!(edit(&mut main, "undo", &applied)["error"]["code"], "stale");
    let recovery = edit(&mut main, "preview_recovery", &applied);
    assert_eq!(recovery["changed_texts"], 1, "{recovery}");
    assert!(shows(&side, REVIEWED) && !shows(&side, HINT));
    editor(&side, NEXT);
    let restored = edit(&mut main, "recover", &recovery);
    assert_eq!(restored["recovered"], true, "{restored}");
    settle(&mut side);
    assert!(shows(&side, HINT) && !shows(&side, REVIEWED));
    editor(&side, NEXT);
    assert_eq!(
        restored["revision"],
        inspector.check(&mut main, &side, "dirty")
    );
    inspector.idle(&mut main);
    assert_eq!(fs::read_to_string(&file).unwrap(), ORIGINAL);

    // No refocus or synthetic Save message after recovery.
    command(&mut side, 's');
    inspector.check(&mut main, &side, "saving");
    let saved = inspector.save(&mut main, &file, NEXT);
    deliver(&mut main, &mut side, saved);
    inspector.check(&mut main, &side, "clean");
    reload(&mut main, &mut side, "private next");
    editor(&side, NEXT);
    assert!(shows(&side, HINT));
    inspector.check(&mut main, &side, "clean");
}

#[test]
fn only_the_picked_project_file_and_trusted_editor_have_access() {
    use moonframe_core::{Data, Devtools, SHELL};
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("main.luau");
    let other = project.path().join("other.luau");
    fs::write(&other, ORIGINAL).unwrap();
    let (mut main, mut side, inspector) = open_source(&project, Session::Inspect);
    let save = |path: &Path| Devtools::Save {
        path: path.to_str().unwrap().into(),
        text: FIRST.into(),
        reply: Data::map([("ticket", Data::Integer(99))]),
    };
    assert!(!main.state.source_request(SHELL, save(&file)));
    assert!(main.state.source_request(DEVTOOLS, save(&other)));
    // A legitimate save forms an ordered barrier behind the refused jobs.
    focus(&mut side);
    replace(&mut side, NEXT);
    command(&mut side, 's');
    let done = inspector.save(&mut main, &file, NEXT);
    assert_eq!(fs::read_to_string(&other).unwrap(), ORIGINAL);
    assert!(inspector.files.try_recv().is_err());

    // A higher layer with even the same code is a different source.
    let replacement = project.path().join("mods/devtools/main.luau");
    fs::create_dir_all(replacement.parent().unwrap()).unwrap();
    fs::write(&replacement, DEVTOOLS_SOURCE).unwrap();
    main.state.workspace_mut().reload();
    assert_eq!(
        main.state.workspace().slot(DEVTOOLS).unwrap().source(),
        Some(replacement.as_path())
    );
    assert!(!main.update_if(done));
    assert!(main.state.source_access.is_none());
    assert!(!main.state.source_request(DEVTOOLS, save(&file)));
    assert_eq!(fs::read_to_string(&file).unwrap(), NEXT);
}

#[test]
#[ignore = "headless Rune source file worker, see plans/save-rune.md"]
fn save_request_to_wake() {
    let project = tempfile::tempdir().unwrap();
    let file = project.path().join("main.luau");
    let (mut main, mut side, inspector) = open_source(&project, Session::Inspect);
    focus(&mut side);
    println!("\nsample,poll_ns,wake_ns,completion_ns");
    for i in 0..20 {
        let version = if i % 2 == 0 {
            FIRST
        } else {
            NEXT
        };
        replace(&mut side, version);
        command(&mut side, 's');
        let start = Instant::now();
        main.update_if(|ui, tx| poll(ui, 0., tx));
        let submitted = start.elapsed().as_nanos();
        let callback = inspector.completion();
        let ready = start.elapsed().as_nanos();
        let deliver = Instant::now();
        assert!(main.update_if(callback));
        let delivered = deliver.elapsed().as_nanos();
        assert_eq!(fs::read_to_string(&file).unwrap(), version);
        settle(&mut main);
        settle(&mut side);
        inspector.check(&mut main, &side, "clean");
        if i >= 4 {
            println!("{},{submitted},{ready},{delivered}", i - 4);
        }
    }
}

fn measured_input(project: &TempDir, inspect: bool) -> (u128, u128) {
    let opening = Instant::now();
    let (mut main, mut side, files) = open_pending(project);
    let done = files.recv_timeout(Duration::from_secs(5)).unwrap();
    deliver(&mut main, &mut side, done);
    let inspector = inspect.then(|| {
        let mut agent = Inspector::attach(&mut main.state, &Session::Inspect, files);
        agent.pick(&mut main);
        agent
    });
    focus(&mut side);
    let ready = opening.elapsed().as_nanos();
    editor(&side, ORIGINAL);
    assert!(!shows(&side, "● Unsaved"));
    assert_eq!(main.state.window_agent.is_some(), inspect);
    let event = KeyEvent {
        key: Key::Text("z".into()),
        mods: Mods::default(),
    };
    let started = Instant::now();
    side.key(event);
    side.frame(FRAME);
    let elapsed = started.elapsed().as_nanos();
    assert!(shows(&side, "● Unsaved"));
    let text = side.state.fields.borrow()["devtools:devtools-source"]
        .edit
        .text
        .clone();
    assert_ne!(text, ORIGINAL);
    assert_eq!(text.replacen('z', "", 1), ORIGINAL);
    editor(&side, &text);
    if let Some(agent) = inspector {
        settle(&mut side);
        agent.check(&mut main, &side, "dirty");
    }
    (ready, elapsed)
}

#[test]
#[ignore = "paired Rune DevTools inspection costs, see plans/save-rune.md"]
fn paired_source_input() {
    let project = tempfile::tempdir().unwrap();
    fs::write(project.path().join("main.luau"), ORIGINAL).unwrap();
    println!("\npair,inspection,open_to_focus_ns,key_to_dirty_frame_ns");
    for i in 0..20 {
        let first = i % 2 != 0;
        for inspect in [first, !first] {
            let (ready, elapsed) = measured_input(&project, inspect);
            if i >= 4 {
                println!("{},{inspect},{ready},{elapsed}", i - 4);
            }
        }
    }
}
