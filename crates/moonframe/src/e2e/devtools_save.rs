//! The shipped Source tab, including its code editor and real host file requests.
// keep-sorted start
mod reload;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod review;
// keep-sorted end

use {
    crate::{
        app::MainWindow,
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
        inspect::{Pickable, Placed, source_of},
        launch::InitialCapture,
    },
    gpui_kit::{AppContext as _, Entity, Modifiers},
    moonframe_core::{ActionPermission, CaptureGrant, DEVTOOLS, Roots, SHELL},
    moonframe_providers::window_agent::{AgentClient, EditPermission, WindowAgent},
    serde_json::{Value, json},
    std::{
        fs,
        os::unix::fs::MetadataExt as _,
        sync::mpsc,
        time::{Duration, Instant},
    },
};

const SAVE: &str = if cfg!(target_os = "macos") {
    "cmd-s"
} else {
    "ctrl-s"
};

const DEVTOOLS_SOURCE: &str = include_str!("../../../../app/mods/devtools/main.luau");
const HINT: &str = "saves, and the window reloads";
const REVIEWED: &str = "saves and reloads this window";
const BUTTON: &str = r#"button "Save""#;
const EDITOR: &str = r#"input.devtools-editor "devtools-source""#;

fn shell(version: &str) -> String {
    format!(
        r#"local v='{version}' return mod {{title=v,view=function() return ui.column {{class="picked",grow=true,ui.text {{v}}}} end}}"#
    )
}

const WAIT: Duration = Duration::from_secs(5);

struct Session {
    client: AgentClient,
    query: Value,
    wakes: mpsc::Receiver<Instant>,
    resume: mpsc::Sender<()>,
}

impl Session {
    fn wait(&self, w: &Window<'_>) {
        self.wakes.recv_timeout(WAIT).unwrap();
        w.cx.run_until_parked();
    }

    fn resume(&self) {
        self.resume.send(()).unwrap();
    }
}

fn open_source(cx: &mut TestAppContext) -> (Window<'_>, Session) {
    open_with_agent(cx, std::convert::identity)
}

fn open_with_agent(
    cx: &mut TestAppContext,
    configure: impl FnOnce(WindowAgent) -> WindowAgent,
) -> (Window<'_>, Session) {
    let (mut w, editor) = open_editor(cx);
    let session = inspect(&mut w, editor, configure);
    (w, session)
}

struct Editor {
    started: Instant,
    main: Entity<MainWindow>,
    wakes: mpsc::Receiver<Instant>,
    resume: mpsc::Sender<()>,
}

fn open_editor(cx: &mut TestAppContext) -> (Window<'_>, Editor) {
    open_editor_in(cx, source_folder())
}

fn source_folder() -> tempfile::TempDir {
    let dir = crate::e2e::folder("");
    fs::write(dir.path().join("main.luau"), shell("private")).unwrap();
    fs::create_dir_all(dir.path().join("mods/devtools")).unwrap();
    fs::write(dir.path().join("mods/devtools/main.luau"), DEVTOOLS_SOURCE).unwrap();
    dir
}

fn open_editor_in(cx: &mut TestAppContext, dir: tempfile::TempDir) -> (Window<'_>, Editor) {
    cx.executor().allow_parking();
    let started = Instant::now();
    let workspace = crate::capabilities::open_for_window(dir.path(), false, None);
    let mut main = None;
    let mut w = open_with_root(
        cx,
        workspace,
        dir,
        Registry::default(),
        Natives::default(),
        |view, window, cx| {
            main = Some(view.clone());
            Root::new(view, window, cx)
        },
    );
    w.settle();
    // Hold the actual worker just after the read wake, before it can
    // consume a queued write. Only the worker waits for this gate.
    let (signal, wakes) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    w.app.update(w.cx, |app, _| {
        app.after_source_wake(move || {
            if signal.send(Instant::now()).is_ok() {
                let _ = gate.recv_timeout(WAIT);
            }
        });
    });
    w.keys("cmd-alt-j");
    w.keys("cmd-alt-i");
    w.click("picked");
    wakes.recv_timeout(WAIT).unwrap();
    w.cx.run_until_parked();
    let tab = control(&w, r#"text.tabs-label "Source""#);
    w.click_at(tab.visible.center());

    (w, Editor {
        started,
        main: main.unwrap(),
        wakes,
        resume,
    })
}

fn inspect(
    w: &mut Window<'_>,
    editor: Editor,
    configure: impl FnOnce(WindowAgent) -> WindowAgent,
) -> Session {
    // A second Inspect click would change the file under edit. Give the
    // agent the owner of the Save button from the drawn frame.
    let save = control(w, BUTTON);
    let (agent, client) = WindowAgent::new(CaptureGrant {
        owner: DEVTOOLS,
        inputs: &[],
    });
    editor.main.update(w.cx, |main, cx| {
        main.install_capture(
            InitialCapture::Agent(configure(
                agent.with_actions(ActionPermission::Read).with_inspection(),
            )),
            cx,
        );
    });
    w.app.update(w.cx, |app, _| {
        app.workspace
            .finish_capture_pick(|ws| Some(source_of(&save, ws).0))
    });
    let catalog = request(w, &client, json!({"method":"actions"}));
    assert_eq!(catalog["permission"], "read", "{catalog}");
    let mut candidates = catalog["actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| {
            item["supported"] == true && item["disabled"] == true && item["ambiguous"] == false
        });
    let item = candidates.next().expect("disabled Save control");
    assert!(candidates.next().is_none(), "{catalog}");
    let query =
        json!({"method":"query","owner":catalog["owner"],"action":item["action"],"id":item["id"]});
    assert_eq!(
        query,
        json!({"method":"query","owner":DEVTOOLS,"action":"devtools.save","id":"source"})
    );
    Session {
        client,
        query,
        wakes: editor.wakes,
        resume: editor.resume,
    }
}

fn control(w: &Window<'_>, label: &str) -> Placed {
    w.cx.read_entity(&w.app, |app, _| {
        let sink = app.inspector.recorded();
        let frame = sink.borrow();
        frame
            .iter()
            .find(|node| node.crumb.label.starts_with(label))
            .unwrap_or_else(|| {
                panic!(
                    "missing {label}: {:?}",
                    frame.iter().map(|p| &p.crumb.label).collect::<Vec<_>>()
                )
            })
            .clone()
    })
}

fn request(w: &Window<'_>, client: &AgentClient, value: Value) -> Value {
    let reply = client.submit(value).unwrap();
    w.cx.run_until_parked();
    let result = reply.try_recv().unwrap();
    let public = result.to_string();
    for hidden in ["private", "main.luau", "local v=", HINT, REVIEWED] {
        assert!(!public.contains(hidden), "{result}");
    }
    result
}

fn check(w: &Window<'_>, session: &Session, loaded: &str, current: &str) {
    let disabled = loaded == current;
    w.cx.read_entity(&w.app, |app, cx| {
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        assert_eq!(
            app.inputs.text(DEVTOOLS, "devtools-source", cx),
            Some(shell(current))
        );
        let state = ws.slot(DEVTOOLS).unwrap().state().unwrap().unwrap();
        let file = state.get("source").unwrap();
        assert_eq!(
            file.get("loaded").unwrap().as_str(),
            Some(shell(loaded).as_str())
        );
        assert_eq!(
            file.get("text").unwrap().as_str(),
            Some(shell(current).as_str())
        );
    });
    check_action(
        w,
        session,
        if disabled {
            "clean"
        } else {
            "dirty"
        },
    );
}

fn check_action(w: &Window<'_>, session: &Session, reason: &str) {
    let disabled = reason != "dirty";
    let mut command = session.query.clone();
    let query = request(w, &session.client, command.clone());
    assert_eq!(query["item"]["disabled"], disabled, "{query}");
    command["method"] = json!("explain");
    command["revision"] = query["revision"].clone();
    let report = request(w, &session.client, command);
    assert_eq!(report["observed"]["disabled"], disabled, "{report}");
    assert_eq!(report["declared"]["action"]["reason"], reason, "{report}");
}

fn reload(w: &mut Window<'_>, version: &str) {
    w.keys("cmd-r");
    w.cx.read_entity(&w.app, |app, _| {
        assert_eq!(
            app.workspace
                .slot(SHELL)
                .unwrap()
                .meta()
                .unwrap()
                .title
                .as_deref(),
            Some(version)
        );
    });
}

#[gpui_kit::test]
fn shortcut_then_button_save_only_the_submitted_version(cx: &mut TestAppContext) {
    let (mut w, session) = open_source(cx);
    let file = w._folder.path().join("main.luau");
    check(&w, &session, "private", "private");
    let original = fs::File::open(&file).unwrap();
    let button = control(&w, BUTTON).visible.center();
    w.click_at(button);
    w.click_at(control(&w, EDITOR).visible.center());
    w.keys(SAVE);
    check(&w, &session, "private", "private");
    // The host saves by atomic rename. An unwanted identical write changes the inode.
    assert_eq!(
        fs::metadata(&file).unwrap().ino(),
        original.metadata().unwrap().ino()
    );
    position(&mut w);
    w.typed("x");
    check(&w, &session, "private", "xprivate");
    session.resume();
    let start = Instant::now();
    w.cx.simulate_keystrokes(SAVE);
    let dispatch = start.elapsed();
    session.wait(&w);
    assert_eq!(fs::read_to_string(&file).unwrap(), shell("xprivate"));
    eprintln!(
        "shortcut dispatch {dispatch:?}, through file check {:?}",
        start.elapsed()
    );
    w.settle();
    check(&w, &session, "xprivate", "xprivate");
    w.typed("y");
    reload(&mut w, "xprivate");
    check(&w, &session, "xprivate", "xyprivate");
    let button = control(&w, BUTTON).visible.center();
    w.cx.simulate_mouse_move(button, None, Modifiers::none());
    session.resume();
    let start = Instant::now();
    w.cx.simulate_click(button, Modifiers::none());
    let dispatch = start.elapsed();
    session.wait(&w);
    assert_eq!(fs::read_to_string(&file).unwrap(), shell("xyprivate"));
    eprintln!(
        "click dispatch {dispatch:?}, through file check {:?}",
        start.elapsed()
    );
    w.settle();
    reload(&mut w, "xyprivate");
    check(&w, &session, "xyprivate", "xyprivate");
}

fn position(w: &mut Window<'_>) {
    w.keys(if cfg!(target_os = "macos") {
        "cmd-a left"
    } else {
        "ctrl-a left"
    });
    w.keys(&["right"; "local v='".len()].join(" "));
}

#[gpui_kit::test]
fn newer_input_while_the_worker_is_paused(cx: &mut TestAppContext) {
    let (mut w, session) = open_source(cx);
    let file = w._folder.path().join("main.luau");
    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("x");
    check(&w, &session, "private", "xprivate");
    w.keys(SAVE);
    check_action(&w, &session, "saving");
    w.typed("y");
    w.keys(SAVE);
    check_action(&w, &session, "saving");
    w.cx.read_entity(&w.app, |app, cx| {
        assert_eq!(
            app.inputs.text(DEVTOOLS, "devtools-source", cx),
            Some(shell("xyprivate"))
        );
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), shell("private"));
    // A watcher reload can race delivery of a completed write. Keep the
    // same trusted owner's session and ticket through a manual reload.
    session.resume();
    session.wakes.recv_timeout(WAIT).unwrap();
    reload(&mut w, "xprivate");
    w.settle();
    assert_eq!(fs::read_to_string(file).unwrap(), shell("xprivate"));
    check(&w, &session, "xprivate", "xyprivate");
}

fn check_hint(w: &Window<'_>, expected: &str) {
    w.cx.read_entity(&w.app, |app, _| {
        let sink = app.inspector.recorded();
        let frame = sink.borrow();
        let hints: Vec<_> = frame
            .iter()
            .filter_map(|node| {
                let Some(Pickable::Text(text)) = &node.crumb.block else {
                    return None;
                };
                if !matches!(text.as_str(), HINT | REVIEWED) {
                    return None;
                }
                assert_eq!(node.visible, node.bounds);
                Some(text.as_str())
            })
            .collect();
        assert_eq!(hints, [expected]);
    });
}

#[gpui_kit::test]
fn recover_hint_then_save_the_native_draft(cx: &mut TestAppContext) {
    assert_eq!(DEVTOOLS_SOURCE.matches(HINT).count(), 1);
    let (mut w, session) = open_with_agent(cx, |agent| {
        agent.with_edit(
            DEVTOOLS_SOURCE,
            DEVTOOLS_SOURCE.replace(HINT, REVIEWED),
            EditPermission::ApplyUndoAndRecover,
        )
    });
    let file = w._folder.path().join("main.luau");
    let client = &session.client;
    let edit = |w: &Window<'_>, method: &str, ticket: &Value| {
        request(
            w,
            client,
            json!({"method":method,"revision":ticket["revision"]}),
        )
    };
    let grants = request(&w, client, json!({"method":"describe"}));
    assert_eq!(grants["action_permission"], "read");
    assert_eq!(grants["inspection_enabled"], true);
    let ready = request(&w, client, json!({"method":"status"}));
    assert_eq!(ready["state"], "ready", "{ready}");
    check(&w, &session, "private", "private");
    let preview = edit(&w, "preview", &ready);
    assert_eq!(preview["changed_texts"], 1, "{preview}");
    check_hint(&w, HINT);
    let applied = edit(&w, "apply", &preview);
    assert_eq!(applied["applied"], true, "{applied}");
    check_hint(&w, REVIEWED);
    check(&w, &session, "private", "private");

    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("x");
    check(&w, &session, "private", "xprivate");
    assert_eq!(
        edit(&w, "undo", &applied),
        json!({"error":{"code":"stale"}})
    );
    let preview = edit(&w, "preview_recovery", &applied);
    assert_eq!(preview["changed_texts"], 1, "{preview}");
    check_hint(&w, REVIEWED);
    let recovered = edit(&w, "recover", &preview);
    assert_eq!(recovered["recovered"], true, "{recovered}");
    check_hint(&w, HINT);
    check(&w, &session, "private", "xprivate");
    assert_eq!(fs::read_to_string(&file).unwrap(), shell("private"));

    session.resume();
    w.keys(SAVE);
    session.wait(&w);
    assert_eq!(fs::read_to_string(file).unwrap(), shell("xprivate"));
    check(&w, &session, "xprivate", "xprivate");
    assert_eq!(
        fs::read_to_string(w._folder.path().join("mods/devtools/main.luau")).unwrap(),
        DEVTOOLS_SOURCE
    );
}

#[gpui_kit::test]
fn a_late_revert_cannot_replace_a_newer_save(cx: &mut TestAppContext) {
    let (mut w, session) = open_source(cx);
    let file = w._folder.path().join("main.luau");
    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("x");
    w.click_at(control(&w, r#"button "Revert""#).visible.center());
    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("y");
    w.keys(SAVE);
    check_action(&w, &session, "saving");

    // Release the read only. Its ticket belongs to the earlier draft.
    session.resume();
    session.wait(&w);
    check_action(&w, &session, "saving");
    assert_eq!(fs::read_to_string(&file).unwrap(), shell("private"));
    session.resume();
    session.wait(&w);
    assert_eq!(fs::read_to_string(file).unwrap(), shell("yxprivate"));
    check(&w, &session, "yxprivate", "yxprivate");
}

#[gpui_kit::test]
fn closing_the_main_window_cancels_a_queued_save(cx: &mut TestAppContext) {
    let (mut w, session) = open_source(cx);
    let file = w._folder.path().join("main.luau");
    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("x");
    w.keys(SAVE);
    check_action(&w, &session, "saving");
    // Keep the workspace alive, as a separate mod window can.
    w.cx.update(|window, _| window.remove_window());
    w.cx.run_until_parked();
    session.resume();
    assert_eq!(
        session.wakes.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(fs::read_to_string(file).unwrap(), shell("private"));
    w.cx.read_entity(&w.app, |app, _| {
        let state = app
            .workspace
            .slot(DEVTOOLS)
            .unwrap()
            .state()
            .unwrap()
            .unwrap();
        let source = state.get("source").unwrap();
        assert!(source.get("ticket").is_none());
        assert!(source.get("saving").is_none());
        assert_eq!(
            source.get("text").unwrap().as_str(),
            Some(shell("xprivate").as_str())
        );
    });
}

#[gpui_kit::test]
#[ignore = "headless GPUI Source timing, run in isolation"]
fn first_dirty_frame(cx: &mut TestAppContext) {
    const WARMUP: usize = 4;
    const SAMPLES: usize = 16;
    eprintln!("phase,pair,agent,open_to_ready_us,key_to_dirty_us");
    for pair in 0..WARMUP + SAMPLES {
        for active in [pair % 2 != 0, pair % 2 == 0] {
            let mut app = cx.new_app();
            let (mut w, editor) = open_editor(&mut app);
            editor.resume.send(()).unwrap();
            let started = editor.started;
            let session = active.then(|| inspect(&mut w, editor, std::convert::identity));
            w.click_at(control(&w, EDITOR).visible.center());
            position(&mut w);
            let before = w.cx.read_entity(&w.app, |app, cx| {
                assert_eq!(
                    app.inputs.text(DEVTOOLS, "devtools-source", cx),
                    Some(shell("private"))
                );
                app.inspector.frame()
            });
            let ready = started.elapsed();
            let key = Instant::now();
            w.cx.simulate_keystrokes("x");
            let elapsed = key.elapsed();
            w.cx.read_entity(&w.app, |app, cx| {
                assert_eq!(app.inspector.frame(), before + 1);
                assert_eq!(
                    app.inputs.text(DEVTOOLS, "devtools-source", cx),
                    Some(shell("xprivate"))
                );
            });
            let status = control(&w, r#"text.devtools-warn "● Unsaved""#);
            assert_eq!(status.visible, status.bounds);
            if let Some(session) = session {
                check(&w, &session, "private", "xprivate");
            }
            let phase = if pair < WARMUP {
                "warmup"
            } else {
                "sample"
            };
            eprintln!(
                "{phase},{pair},{active},{},{}",
                ready.as_micros(),
                elapsed.as_micros()
            );
        }
    }
}

#[gpui_kit::test]
fn a_package_replacing_the_editor_cannot_receive_its_read(cx: &mut TestAppContext) {
    let (mut w, session) = open_source(cx);
    w.click_at(control(&w, EDITOR).visible.center());
    position(&mut w);
    w.typed("x");
    w.click_at(control(&w, r#"button "Revert""#).visible.center());

    // Change the trust boundary directly before the wake, bypassing the
    // usual reload cancellation to exercise the delivery check itself.
    let package = tempfile::tempdir().unwrap();
    fs::create_dir_all(package.path().join("mods/devtools")).unwrap();
    let replacement = package.path().join("mods/devtools/main.luau");
    fs::write(&replacement, DEVTOOLS_SOURCE).unwrap();
    let roots = Roots::with_packages(
        w._folder.path().to_owned(),
        [package.path().to_owned()],
        None,
    );
    let before = w.app.update(w.cx, |app, _| {
        app.workspace.set_roots(roots);
        let slot = app.workspace.slot(DEVTOOLS).unwrap();
        assert_eq!(slot.source(), Some(replacement.as_path()));
        assert!(!app.workspace.roots().in_app_layer(&replacement));
        slot.state().unwrap().unwrap()
    });
    session.resume();
    session.wait(&w);
    session.resume();
    assert_eq!(
        session.wakes.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    w.cx.read_entity(&w.app, |app, _| {
        assert_eq!(
            app.workspace
                .slot(DEVTOOLS)
                .unwrap()
                .state()
                .unwrap()
                .unwrap(),
            before
        );
    });
}
