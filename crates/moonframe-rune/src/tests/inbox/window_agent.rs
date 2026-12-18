//! A private session on a real Rune runtime. Only the event loop is driven
//! by hand: each wake delivers Rune's update_if callback to the test thread.
use {
    crate::{
        AgentClient, EditPermission, Moonframe, Ui, WindowAgent, on_key, poll,
        tests::{
            FRAME, click_at,
            inbox::{focused, key, position, visible_names},
            rect_of, settle, shows,
        },
        view,
    },
    moonframe_core::{CaptureGrant, CapturePicker, Data, Node},
    rune::{Env, Key, KeyEvent, Mods, Runtime, Tx},
    serde_json::{Value, json},
    std::{fs, path::Path, sync::mpsc},
    tempfile::TempDir,
};

const GRANT: CaptureGrant<'_> = CaptureGrant {
    owner: "left",
    inputs: &["left"],
};
const OWNER: &str = r#"
local conversations = use "conversation-list"
return mod {
    init = function(previous) return previous or { query = "" } end,
    update = function(state, msg)
        if msg.select then state.selected = msg.select end
        if msg.typed then state.query = msg.value end
        return state
    end,
    view = function(state, app)
        return ui.column { width=400, gap="none",
            ui.input { id="search", value=state.query, change={typed=true} },
            ui.column { height=384,
                conversations { list_id="threads", conversations=app.left or {},
                    action="inbox.open", selected=state.selected },
            },
        }
    end,
}
"#;

fn inbox() -> (TempDir, Ui) {
    inbox_from(OWNER)
}

fn inbox_from(owner: &str) -> (TempDir, Ui) {
    // The usual test folder symlinks components into the checkout. Take
    // private copies here so that edits cannot touch the source files.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.luau"),
        r#"return mod {
        menus = {{ title="View", items={
            { label="Inspect Element", command="inspect", shortcut="secondary-alt-i" },
            { label="Reload", command="reload", shortcut="secondary-r" },
        }}},
        view = function() return ui.row { grow=true, ui.mount "left" } end
    }"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("mods/left")).unwrap();
    fs::write(root.join("mods/left/main.luau"), owner).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    for file in [
        "style.luau",
        "components/avatar.luau",
        "components/count-bubble.luau",
        "components/conversation-list.luau",
    ] {
        fs::copy(app.join(file), root.join(file)).unwrap();
    }
    let ui = Ui::open(root.to_owned(), None);
    ui.workspace_mut().set_host("left", feed());
    (dir, ui)
}

fn runtime(ui: Ui) -> Runtime<Ui> {
    let mut window = Runtime::new(ui, view, (400., 600.), Env::new(true, 1.));
    window.poll = Some(poll);
    window.on_key = Some(on_key);
    settle(&mut window);
    window
}

fn feed() -> Data {
    Data::List(
        (0..80)
            .map(|i| {
                let id = Data::String(format!("thread/{i}"));
                Data::map([
                    ("id", id.clone()),
                    ("name", id),
                    ("draft", Data::Bool(i == 34)),
                    ("preview", Data::String(format!("sample {i}"))),
                ])
            })
            .collect(),
    )
}

type Drain = fn(&mut Ui, &mut Tx) -> bool;

struct Session {
    client: AgentClient,
    wakes: mpsc::Receiver<Drain>,
}

impl Session {
    fn attach(ui: &mut Ui) -> Self {
        let (agent, client) = WindowAgent::new(GRANT);
        Self::with_agent(ui, agent, client)
    }

    fn with_agent(ui: &mut Ui, agent: WindowAgent, client: AgentClient) -> Self {
        Moonframe::new("inbox")
            .capture_on_pick(CapturePicker::new(GRANT, |_| panic!("replaced grant")))
            .window_agent(agent)
            .configure_capture(ui);
        let (post, wakes) = mpsc::channel();
        ui.install_agent(move |drain| post.send(drain).unwrap());
        Self { client, wakes }
    }

    fn ask(&self, window: &mut Runtime<Ui>, request: Value) -> Value {
        let views = window.state.workspace().views_run();
        let commits = window.stats.commits;
        let deadline = window.wake_deadline();
        let reply = self.client.submit(request).unwrap();
        assert_eq!(reply.try_recv(), Err(mpsc::TryRecvError::Empty));
        let redraw = window.update_if(self.wakes.try_recv().unwrap());
        let answer = reply.try_recv().unwrap();
        let changed = ["applied", "undone", "recovered", "dispatched"]
            .iter()
            .any(|key| answer[*key] == true);
        assert_eq!(redraw, changed, "{answer}");
        assert!(self.wakes.try_recv().is_err());
        if !changed {
            assert_eq!(window.state.workspace().views_run(), views);
        }
        assert_eq!(window.stats.commits, commits);
        assert_eq!(window.wake_deadline(), deadline);
        answer
    }
}

fn shortcut(window: &mut Runtime<Ui>, letter: char, alt: bool) {
    window.key(KeyEvent {
        key: Key::Command(letter),
        mods: Mods {
            cmd: true,
            logo: cfg!(target_os = "macos"),
            ctrl: !cfg!(target_os = "macos"),
            alt,
            ..Mods::default()
        },
    });
    window.frame(FRAME);
}

fn check(window: &Runtime<Ui>, query: &str) {
    focused(window, "left");
    assert_eq!(window.state.fields.borrow()["left:search"].edit.text, query);
    let ws = window.state.workspace();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let state = ws.slot("left").unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("query"), Some(&Data::from(query)));
    assert_eq!(state.get("selected"), Some(&Data::from("thread/34")));
    let list = ws.list("left", "threads").unwrap();
    assert!(matches!(&list.rows[34-list.start], Node::Stack(row) if row.selected));
    let pos = position(window, "left").1;
    assert_eq!(pos.offset[1], 32. * 64. + 11.);
    assert_eq!(pos.viewport[1], 384.);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    search: [f32; 4],
    row: [f32; 4],
    name: [f32; 4],
    preview: [f32; 4],
}

fn geometry(window: &Runtime<Ui>, preview: &str) -> Bounds {
    let elements = window.elements();
    let text = elements
        .iter()
        .find(|el| el.text.as_deref() == Some(preview))
        .unwrap();
    let row = std::iter::successors(Some(text), |el| el.parent.map(|i| &elements[i]))
        .find(|el| el.rect[3] == 64.)
        .unwrap();
    let field = elements.iter().find(|el| el.role == "textbox").unwrap();
    let name = elements
        .iter()
        .find(|el| el.text.as_deref() == Some("thread/34"))
        .unwrap();
    for el in [field, row, name, text] {
        assert_eq!(el.rect, el.visible);
        let [x, y, w, h] = el.rect;
        assert!(x >= 0. && y >= 0. && w > 0. && h > 0. && x + w <= 400. && y + h <= 600.);
    }
    let bounds = Bounds {
        search: field.rect,
        row: row.rect,
        name: name.rect,
        preview: text.rect,
    };
    eprintln!(
        "Rune {preview:?} {bounds:?} scroll {:?}",
        position(window, "left").1.offset
    );
    bounds
}

fn scroll_to_draft(window: &mut Runtime<Ui>) {
    let (handle, _) = position(window, "left");
    window.update(|_, tx| tx.scroll_to_instant(handle, 0., 32. * 64. + 11.));
    settle(window);
}

fn pick(session: &Session, window: &mut Runtime<Ui>) -> String {
    let status = json!({"method":"status"});
    assert_eq!(window.wake_deadline(), None);
    let idle = window.stats.commits;
    assert_eq!(
        session.ask(window, status.clone()),
        json!({"state":"waiting"})
    );
    window.frame(FRAME);
    assert_eq!(window.stats.commits, idle);
    scroll_to_draft(window);
    let target = rect_of(window, |el| el.text.as_deref() == Some("thread/34"));
    click_at(window, target);
    let field = rect_of(window, |el| el.role == "textbox");
    click_at(window, field);
    key(window, Key::Text("a".into()));
    settle(window);
    check(window, "a");

    let names = visible_names(window);
    let before = geometry(window, "Draft: sample 34");
    shortcut(window, 'i', true);
    assert!(window.state.inspecting.asker.is_some());
    click_at(window, target);
    assert!(window.state.inspecting.asker.is_none());
    let ready = session.ask(window, status);
    assert_eq!(ready["state"], "ready", "{ready}");
    assert_eq!(ready["current"], true);
    let token = ready["revision"].as_str().unwrap();
    let verify = json!({"method":"verify","revision":token});
    check(window, "a");
    assert_eq!(visible_names(window), names);
    assert_eq!(geometry(window, "Draft: sample 34"), before);
    assert_eq!(
        session.ask(window, verify),
        json!({"matches":true,"current":true,"revision":token})
    );
    token.to_owned()
}

fn editable_inbox() -> (TempDir, Session, Runtime<Ui>) {
    let (dir, mut ui) = inbox();
    // Keep the UI call sites on their original source lines. The host
    // approves a change to the selected preview alone.
    let expression = r#"(function()
        local feed = table.clone(app.left or {})
        for i, item in feed do
            if item.id == state.selected then
                feed[i] = table.clone(item)
                feed[i].preview = "edited"
                break
            end
        end
        return feed
    end)()"#;
    let candidate = OWNER.replace("app.left or {}", &expression.replace('\n', " "));
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent.with_edit(OWNER, candidate, EditPermission::ApplyAndUndo);
    let session = Session::with_agent(&mut ui, agent, client);
    (dir, session, runtime(ui))
}

#[test]
fn private_preview_apply_and_undo_preserve_the_live_inbox() {
    let (dir, session, mut window) = editable_inbox();
    let capture = pick(&session, &mut window);
    let sibling = Ui::for_window(&window.state, "left");
    let verify = json!({"method":"verify","revision":capture});
    let names = visible_names(&window);
    let before = geometry(&window, "Draft: sample 34");
    let mut revision = capture.clone();
    for (method, result, matches, current) in [
        ("preview", "previewed", true, true),
        ("apply", "applied", false, false),
        ("undo", "undone", true, false),
    ] {
        let commits = window.stats.commits;
        let answer = session.ask(&mut window, json!({"method":method,"revision":revision}));
        assert_eq!(answer[result], true, "{method}: {answer}");
        let next = answer["revision"].as_str().unwrap();
        assert_ne!(next, revision);
        let mut expected = json!({(result):true,"revision":next});
        if method == "preview" {
            expected["changed_texts"] = json!(1);
        }
        assert_eq!(answer, expected);
        revision = next.to_owned();

        assert_eq!(sibling.others_changed(), method != "preview");
        window.frame(FRAME);
        assert_eq!(window.stats.commits > commits, method != "preview");
        for settled in [false, true] {
            if settled {
                settle(&mut window);
            }
            check(&window, "a");
            assert_eq!(visible_names(&window), names);
            let preview = if matches {
                "Draft: sample 34"
            } else {
                "Draft: edited"
            };
            let actual = geometry(&window, preview);
            let mut expected = before;
            // Rune transitions the text width on the first frame in both
            // directions. The restored label must settle at its exact width.
            if !matches || (method == "undo" && !settled) {
                assert!(actual.preview[2] <= before.preview[2]);
                if settled {
                    assert!(actual.preview[2] < before.preview[2]);
                }
                expected.preview[2] = actual.preview[2];
            }
            assert_eq!(actual, expected);
            assert_eq!(shows(&window, "Draft: edited"), !matches);
            assert_eq!(shows(&window, "Draft: sample 34"), matches);
        }
        assert_eq!(
            session.ask(&mut window, verify.clone()),
            json!({"matches":matches,"current":current,"revision":capture})
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("mods/left/main.luau")).unwrap(),
            OWNER
        );
    }
    let retry = json!({"method":"preview","revision":capture});
    assert_eq!(
        session.ask(&mut window, retry),
        json!({"error":{"code":"stale"}})
    );
    assert!(!sibling.others_changed());
}

#[test]
fn closing_the_initial_window_restores_the_inbox_for_a_surviving_window() {
    let (_dir, session, mut main) = editable_inbox();
    let mut side = runtime(Ui::for_window(&main.state, "left"));
    scroll_to_draft(&mut side);
    scroll_to_draft(&mut main);
    assert!(shows(&side, "Draft: sample 34"));
    let capture = pick(&session, &mut main);
    let preview = session.ask(&mut main, json!({"method":"preview","revision":capture}));
    assert_eq!(preview["previewed"], true, "{preview}");
    let apply = session.ask(
        &mut main,
        json!({"method":"apply","revision":preview["revision"]}),
    );
    assert_eq!(apply["applied"], true, "{apply}");
    settle(&mut main);
    assert!(shows(&main, "Draft: edited"));
    settle(&mut side);
    assert!(shows(&side, "Draft: edited"));

    main.update(Ui::close_agent);
    drop(main);
    assert_eq!(
        session
            .client
            .submit(json!({"method":"status"}))
            .unwrap_err(),
        "disconnected"
    );
    settle(&mut side);
    assert!(shows(&side, "Draft: sample 34"));
    assert!(!shows(&side, "Draft: edited"));
}

#[test]
fn inspect_edit_and_undo_keep_the_scrolled_inbox_and_keyboard() {
    let (dir, mut ui) = inbox();
    let file = dir.path().join("components/conversation-list.luau");
    let original = fs::read_to_string(&file).unwrap();
    let edited = original.replace(
        r#"preview = "Draft: " .. preview"#,
        r#"preview = "Unsent draft""#,
    );
    assert_ne!(edited, original);
    let session = Session::attach(&mut ui);
    let mut window = runtime(ui);
    let token = pick(&session, &mut window);
    let verify = json!({"method":"verify","revision":token});
    let names = visible_names(&window);
    let before = geometry(&window, "Draft: sample 34");
    for (source, preview, matches) in [
        (&edited, "Unsent draft", false),
        (&original, "Draft: sample 34", true),
    ] {
        fs::write(&file, source).unwrap();
        shortcut(&mut window, 'r', false);
        check(&window, "a");
        assert_eq!(visible_names(&window), names);
        settle(&mut window);
        check(&window, "a");
        assert_eq!(visible_names(&window), names);
        let mut expected = before;
        let actual = geometry(&window, preview);
        if !matches {
            // A shorter label may change only its own width.
            assert!(actual.preview[2] < before.preview[2]);
            expected.preview[2] = actual.preview[2];
        }
        assert_eq!(actual, expected);
        assert_eq!(shows(&window, "Unsent draft"), !matches);
        assert_eq!(shows(&window, "Draft: sample 34"), matches);
        assert_eq!(
            session.ask(&mut window, verify.clone()),
            json!({"matches":matches,"current":false,"revision":token})
        );
        key(&mut window, Key::Text("b".into()));
        settle(&mut window);
        check(&window, "ab");
        key(&mut window, Key::Backspace);
        settle(&mut window);
        check(&window, "a");
    }
    assert_eq!(fs::read_to_string(file).unwrap(), original);
    assert_eq!(
        session.ask(&mut window, json!({"method":"release","revision":token})),
        json!({"released":true})
    );
    window.update(Ui::close_agent);
    assert_eq!(
        session
            .client
            .submit(json!({"method":"status"}))
            .unwrap_err(),
        "disconnected"
    );
}

#[test]
fn a_secondary_pick_cannot_take_the_session_and_a_queued_read_cannot_outlive_it() {
    let (_dir, mut ui) = inbox();
    let session = Session::attach(&mut ui);
    let side = Ui::for_window(&ui, "left");
    assert!(side.window_agent.is_none());
    let mut main = runtime(ui);
    let mut side = runtime(side);

    // Both windows can hit the very same owner in the shared workspace.
    let status = json!({"method":"status"});
    let pick = |window: &mut Runtime<Ui>| {
        let target = rect_of(window, |el| el.text.as_deref() == Some("thread/2"));
        window.update(|ui, _| ui.inspect_for("left"));
        settle(window);
        click_at(window, target);
        assert!(window.state.inspecting.asker.is_none());
    };
    pick(&mut side);
    assert_eq!(session.ask(&mut main, status.clone())["state"], "waiting");
    pick(&mut main);
    assert_eq!(session.ask(&mut main, status.clone())["state"], "ready");

    let Session { client, wakes } = session;
    let pending = std::thread::spawn(move || {
        let reply = client.submit(json!({"method":"status"})).unwrap();
        (client, reply)
    });
    let (client, reply) = pending.join().unwrap();
    let read = wakes.try_recv().unwrap();
    main.update(Ui::close_agent);
    assert_eq!(reply.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    assert!(!main.update_if(read));
    assert_eq!(client.submit(status).unwrap_err(), "disconnected");
    assert!(shows(&side, "thread/2"));
}

#[test]
fn a_later_picker_replaces_the_agent() {
    let (_dir, mut ui) = inbox();
    let (agent, client) = WindowAgent::new(GRANT);
    let (send, received) = mpsc::channel();
    Moonframe::new("inbox")
        .window_agent(agent)
        .capture_on_pick(CapturePicker::new(GRANT, move |pick| {
            send.send(pick.is_ok()).unwrap()
        }))
        .configure_capture(&mut ui);
    assert_eq!(
        client.submit(json!({"method":"status"})).unwrap_err(),
        "disconnected"
    );
    let mut window = runtime(ui);
    let target = rect_of(&window, |el| el.text.as_deref() == Some("thread/2"));
    shortcut(&mut window, 'i', true);
    click_at(&mut window, target);
    assert!(received.try_recv().unwrap());
}

#[test]
fn typing_between_stream_preview_wakes_rejects_the_old_draw() {
    let (_dir, session, mut window) = editable_inbox();
    let token = pick(&session, &mut window);
    let Session { client, wakes } = session;
    let worker = std::thread::spawn(move || {
        let line = format!("{}\n", json!({"method":"preview","revision":token}));
        let mut output = Vec::new();
        client.serve(line.as_bytes(), &mut output).unwrap();
        serde_json::from_slice::<Value>(&output).unwrap()
    });
    let wake = || {
        wakes
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    };
    // The test drives the two real event-loop callbacks independently.
    // No sleep or scheduling assumption about the baseline VM is needed.
    assert!(!window.update_if(wake()));
    key(&mut window, Key::Text("b".into()));
    settle(&mut window);
    check(&window, "ab");
    assert!(!window.update_if(wake()));
    assert_eq!(worker.join().unwrap(), json!({"error":{"code":"stale"}}));
    assert!(!window.update_if(wake())); // EOF cleanup
    assert!(wakes.try_recv().is_err());
    check(&window, "ab");
    assert!(shows(&window, "Draft: sample 34"));
}

#[test]
fn picked_actions_preserve_text_focus_and_scroll() {
    let (_dir, mut ui) = inbox();
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent
        .with_actions(moonframe_core::ActionPermission::Operate)
        .with_inspection();
    let session = Session::with_agent(&mut ui, agent, client);
    let mut window = runtime(ui);
    let token = pick(&session, &mut window);
    let action = |method: &str, id: &str, revision: &str| {
        json!({
            "method":method,"owner":GRANT.owner,"action":"inbox.open","id":id,"revision":revision
        })
    };
    let subscribe = action("subscribe", "thread/34", &token);
    let watched = session.ask(&mut window, subscribe);
    assert_eq!(watched["item"]["selected"], true, "{watched}");
    let click = action("invoke", "thread/35", &token);
    let reply = session.ask(&mut window, click.clone());
    assert_eq!(reply["changes"][0]["item"]["selected"], false, "{reply}");
    settle(&mut window);
    focused(&window, "left");
    assert_eq!(session.ask(&mut window, click)["error"]["code"], "stale");
    key(&mut window, Key::Text("b".into()));
    settle(&mut window);
    let query =
        json!({"method":"query","owner":GRANT.owner,"action":"inbox.open","id":"thread/35"});
    let current = session.ask(&mut window, query);
    assert_eq!(current["item"]["selected"], true, "{current}");
    let revision = current["revision"].as_str().unwrap();
    let report = session.ask(&mut window, action("explain", "thread/35", revision));
    assert_eq!(report["observed"]["selected"], true, "{report}");
    let back = session.ask(&mut window, action("invoke", "thread/34", revision));
    assert_eq!(back["changes"][0]["item"]["selected"], true, "{back}");
    settle(&mut window);
    check(&window, "ab");
}

#[test]
fn presentation_recovery_keeps_text_typed_after_apply() {
    let owner = OWNER.replace(
        r#"gap="none","#,
        r#"gap="small", ui.text { "Inbox", tone="muted" },"#,
    );
    let after = owner.replace("small", "large").replace("muted", "accent");
    let (_dir, mut ui) = inbox_from(&owner);
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent.with_presentation_edit(&owner, after, EditPermission::ApplyUndoAndRecover);
    let session = Session::with_agent(&mut ui, agent, client);
    let mut window = runtime(ui);
    let token = pick(&session, &mut window);
    let before = geometry(&window, "Draft: sample 34");
    let send = |window: &mut Runtime<Ui>, op: &str, previous: &Value| {
        session.ask(window, json!({"method":op,"revision":previous["revision"]}))
    };
    let preview = send(&mut window, "preview", &json!({"revision":token}));
    assert_eq!(preview["changed_layout"], 1, "{preview}");
    assert_eq!(preview["changed_styles"], 1);
    assert_eq!(geometry(&window, "Draft: sample 34"), before);
    let applied = send(&mut window, "apply", &preview);
    assert_eq!(applied["applied"], true, "{applied}");
    // Gap changes animate for longer than the ordinary 30-frame settle.
    for _ in 0..60 {
        window.frame(FRAME);
    }
    let shifted = geometry(&window, "Draft: sample 34");
    assert!(shifted.row[1] > before.row[1]);
    key(&mut window, Key::Text("b".into()));
    settle(&mut window);
    check(&window, "ab");
    assert_eq!(
        send(&mut window, "undo", &applied)["error"]["code"],
        "stale"
    );
    let restore = send(&mut window, "preview_recovery", &applied);
    assert_eq!(restore["previewed"], true, "{restore}");
    assert_eq!(geometry(&window, "Draft: sample 34"), shifted);
    let recovered = send(&mut window, "recover", &restore);
    assert_eq!(recovered["recovered"], true, "{recovered}");
    for _ in 0..60 {
        window.frame(FRAME);
    }
    check(&window, "ab");
    assert_eq!(geometry(&window, "Draft: sample 34"), before);
    key(&mut window, Key::Text("c".into()));
    settle(&mut window);
    check(&window, "abc");
}
