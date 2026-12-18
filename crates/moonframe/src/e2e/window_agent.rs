//! A host's private session on a scrolled, keyboard-focused conversation.
use {
    crate::{
        Moonframe,
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
    },
    gpui_kit::{
        AppContext as _, Bounds, FocusHandle, Modifiers, Pixels, ScrollDelta, ScrollEvent,
        TouchPhase, VisualTestContext, point, px,
    },
    moonframe_core::{CaptureGrant, CapturePicker, Data, Node},
    moonframe_providers::window_agent::{AgentClient, EditPermission, WindowAgent},
    serde_json::{Value, json},
    std::{cell::Cell, fs, path::Path, rc::Rc},
};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: "left",
    inputs: &["left"],
};
const FILE: &str = "components/conversation-list.luau";
const THREAD: usize = 74;
const FIRST_SCROLL: f32 = (THREAD - 5) as f32 * 64.;
const OWNER: &str = r#"
local conversations = use "conversation-list"
return mod {
    init = function(previous) return previous or { hits = 0 } end,
    update = function(state, msg)
        if msg == "next" then
            state.hits += 1
        else
            state.selected = msg.select
        end
    end,
    view = function(state, app)
        return ui.column { class = "inbox", width = 360, height = 384,
            keys = { down = "next" },
            conversations {
                list_id = "threads", action = "inbox.open",
                conversations = app.left or {}, selected = state.selected,
            },
        }
    end,
}
"#;

fn inbox(cx: &mut TestAppContext, launch: Moonframe) -> Window<'_> {
    inbox_from(cx, launch, OWNER)
}

fn inbox_from<'a>(cx: &'a mut TestAppContext, launch: Moonframe, owner: &str) -> Window<'a> {
    // The shared e2e folder symlinks components. Edits need real private copies.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    fs::write(
        root.join("main.luau"),
        r#"return mod {
            update = function(state, msg)
                if msg == "pop" then
                    return state, { { to = "app:window", msg = { open = "left" } } }
                end
            end,
            view = function() return ui.mount "left" end,
        }"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("mods/left")).unwrap();
    fs::write(root.join("mods/left/main.luau"), owner).unwrap();
    fs::create_dir(root.join("components")).unwrap();
    for file in [
        "style.luau",
        FILE,
        "components/avatar.luau",
        "components/count-bubble.luau",
    ] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    let mut workspace = crate::capabilities::open_for_window(root, false, None);
    let feed = (0..128)
        .map(|i| {
            Data::map([
                ("id", Data::String(format!("thread-{i}"))),
                ("name", Data::String(format!("Thread {i}"))),
                (
                    "color",
                    Data::from(if i == THREAD {
                        "#ff0000"
                    } else {
                        "#0000ff"
                    }),
                ),
                ("draft", Data::Bool(i == THREAD)),
                ("preview", Data::from("Sample")),
            ])
        })
        .collect();
    workspace.set_host("left", Data::List(feed));
    let mut window = open_with_root(
        cx,
        workspace,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            main.update(cx, |main, cx| {
                main.install_capture(launch.capture.unwrap(), cx)
            });
            Root::new(main, window, cx)
        },
    );
    window.settle();
    // Go past the initially built range, leaving our draft in the sixth row.
    window.wheel("inbox", FIRST_SCROLL);
    window
}

// Only the draft paints a red avatar. Measure its real scene bounds in points.
fn avatar(window: &mut Window<'_>) -> Bounds<Pixels> {
    window.cx.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .find_map(|quad| {
                let color = quad.background.as_solid()?.to_rgb();
                let bounds = quad.bounds.map(|v| px(v.0 / window.scale_factor()));
                (color.r > 0.99
                    && color.g < 0.01
                    && color.b < 0.01
                    && bounds.size.width == px(32.)
                    && bounds.size.height == px(32.))
                .then_some(bounds)
            })
            .expect("painted draft avatar")
    })
}

fn request(window: &mut Window<'_>, client: &AgentClient, request: Value) -> Value {
    let frame = || {
        window
            .cx
            .read_entity(&window.app, |app, _| app.inspector.frame())
    };
    let before = frame();
    let rx = client.submit(request).unwrap();
    // Run the real wake task without synthesizing frames or calling drain.
    window.cx.run_until_parked();
    let reply = rx.try_recv().unwrap();
    let changed = ["applied", "undone", "recovered", "dispatched"]
        .iter()
        .any(|key| reply[*key] == true);
    assert_eq!(frame() != before, changed, "unexpected redraw for {reply}");
    reply
}

fn inspect(window: &mut Window<'_>, target: Bounds<Pixels>) {
    // The non-studio build leaves developer shortcuts unbound.
    if crate::release() {
        window.cx.dispatch_action(crate::actions::Inspect);
        window.settle();
    } else {
        window.keys("cmd-alt-i");
    }
    window.click_at(target.center());
    window.cx.read_entity(&window.app, |app, _| {
        let picked = app
            .inspector
            .selected
            .as_ref()
            .expect("Inspect Element pick");
        assert_eq!(
            crate::inspect::source_of(picked, &app.workspace).0,
            GRANT.owner
        );
        assert!(picked.visible.contains(&target.center()));
        eprintln!("picked={:?} visible={:?}", picked.bounds, picked.visible);
    });
}

fn picked_row(window: &Window<'_>) -> Bounds<Pixels> {
    window.cx.read_entity(&window.app, |app, _| {
        let inspector = &app.inspector;
        let picked = inspector.selected.as_ref().unwrap();
        let trail = picked.crumb.trail();
        let path = trail
            .iter()
            .find(|node| node.label == "row.conversation-list-row")
            .and_then(|node| node.path.as_deref())
            .expect("picked conversation row");
        inspector.placed(path).unwrap().bounds
    })
}

fn draft(node: &Node) -> Option<&str> {
    match node {
        Node::Text(text)
            if text
                .look
                .class
                .iter()
                .any(|c| c == "conversation-list-draft") =>
        {
            Some(&text.text)
        },
        Node::Stack(stack) => stack.children.iter().find_map(draft),
        _ => None,
    }
}

fn check_inbox(
    window: &mut Window<'_>,
    focus: &FocusHandle,
    bounds: Bounds<Pixels>,
    expected: &str,
    hits: i64,
) {
    assert!(window.cx.update(|window, _| focus.is_focused(window)));
    assert_eq!(avatar(window), bounds);
    window.cx.read_entity(&window.app, |app, _| {
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let state = ws.slot("left").unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("hits"), Some(&Data::Integer(hits)));
        let id = format!("thread-{THREAD}");
        assert_eq!(state.get("selected"), Some(&Data::String(id.clone())));
        let list = ws.list("left", "threads").unwrap();
        let row = &list.rows[THREAD - list.start];
        assert!(matches!(row, Node::Stack(stack) if stack.selected));
        assert_eq!(row.semantic_action().unwrap().id, id);
        assert_eq!(draft(row), Some(expected));
    });
}

fn check(
    window: &mut Window<'_>,
    focus: &FocusHandle,
    bounds: Bounds<Pixels>,
    expected: &str,
    hits: i64,
) {
    check_inbox(window, focus, bounds, expected, hits - 1);
    window.keys("down");
    window.cx.read_entity(&window.app, |app, _| {
        let state = app
            .workspace
            .slot("left")
            .unwrap()
            .state()
            .unwrap()
            .unwrap();
        assert_eq!(state.get("hits"), Some(&Data::Integer(hits)));
    });
    eprintln!("hits={hits} draft={expected} avatar={:?}", avatar(window));
}

#[gpui_kit::test]
fn picked_owner_follows_clicks_and_dispatches_while_scrolled(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent
        .with_actions(moonframe_core::ActionPermission::Operate)
        .with_inspection();
    let mut window = inbox(cx, Moonframe::new("inbox").window_agent(agent));
    let bounds = avatar(&mut window);
    window.click_at(bounds.center());
    let focus = window.cx.update(|window, cx| window.focused(cx).unwrap());
    inspect(&mut window, bounds);
    let target = |method: &str| {
        json!({
            "method":method, "owner":GRANT.owner,
            "action":"inbox.open", "id":format!("thread-{THREAD}")
        })
    };
    let query = request(&mut window, &client, target("query"));
    assert_eq!(query["item"]["selected"], true, "{query}");
    let mut command = target("subscribe");
    command["revision"] = query["revision"].clone();
    let watch = request(&mut window, &client, command.clone());
    assert_eq!(watch["subscribed"], true, "{watch}");
    let mut other = bounds.center();
    other.y -= px(64.);
    window.click_at(other);
    let changes = json!({"method":"changes","owner":GRANT.owner});
    let update = request(&mut window, &client, changes.clone());
    assert_eq!(update["changes"][0]["item"]["selected"], false, "{update}");
    assert_eq!(
        request(&mut window, &client, changes),
        json!({"changes":[]})
    );
    command["method"] = json!("invoke");
    let stale = request(&mut window, &client, command.clone());
    assert_eq!(stale["error"]["code"], "stale", "{stale}");
    command["revision"] = update["changes"][0]["revision"].clone();
    let applied = request(&mut window, &client, command);
    assert_eq!(applied["changes"][0]["item"]["selected"], true, "{applied}");
    let mut explain = target("explain");
    explain["revision"] = applied["changes"][0]["revision"].clone();
    let report = request(&mut window, &client, explain);
    assert_eq!(report["observed"]["selected"], true, "{report}");
    check(&mut window, &focus, bounds, "Draft: Sample", 1);
}

#[gpui_kit::test]
fn inspect_edit_and_undo(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let launch = Moonframe::new("inbox")
        .capture_on_pick(CapturePicker::new(GRANT, |_| panic!("replaced picker")))
        .window_agent(agent);
    let mut window = inbox(cx, launch);
    let path = window._folder.path().join(FILE);
    let source = fs::read_to_string(&path).unwrap();
    let rule = r#"preview = "Draft: " .. preview"#;
    assert_eq!(source.matches(rule).count(), 1);
    let edit = source.replace(rule, r#"preview = "Unsent draft""#);
    let pane = window.bounds("inbox");
    let initial = avatar(&mut window);
    window.wheel("inbox", 203.);
    let scrolled = avatar(&mut window);
    eprintln!("pane={pane:?} initial={initial:?} scrolled={scrolled:?}");
    assert_eq!(initial.top() - scrolled.top(), px(203.));
    window.click_at(scrolled.center());
    let focus = window.cx.update(|window, cx| window.focused(cx).unwrap());
    check(&mut window, &focus, scrolled, "Draft: Sample", 1);
    let status = json!({"method":"status"});
    assert_eq!(
        request(&mut window, &client, status.clone())["state"],
        "waiting"
    );
    inspect(&mut window, scrolled);
    let row = picked_row(&window);
    assert!(row.contains(&scrolled.center()));
    eprintln!("picked row={row:?}");
    let picked = request(&mut window, &client, status);
    assert_eq!(picked["state"], "ready", "{picked}");
    assert_eq!(picked["current"], true);
    assert_eq!(picked["summary"]["inputs"], 1);
    assert_eq!(picked["summary"]["windows"], 1);
    let token = picked["revision"].as_str().unwrap();
    let verify = json!({"method":"verify","revision":token});
    assert_eq!(
        request(&mut window, &client, verify.clone())["matches"],
        true
    );
    check(&mut window, &focus, scrolled, "Draft: Sample", 2);
    assert_eq!(
        request(&mut window, &client, verify.clone())["matches"],
        true
    );
    for (bytes, expected, hits, matches) in [
        (&edit, "Unsent draft", 3, false),
        (&source, "Draft: Sample", 4, true),
    ] {
        fs::write(&path, bytes).unwrap();
        if crate::release() {
            window.cx.dispatch_action(crate::actions::Reload);
            window.settle();
        } else {
            window.keys("cmd-r");
        }
        let report = request(&mut window, &client, verify.clone());
        assert_eq!(
            report,
            json!({"current":false,"revision":token,"matches":matches})
        );
        assert_eq!(picked_row(&window), row);
        check(&mut window, &focus, scrolled, expected, hits);
    }
    assert_eq!(fs::read_to_string(path).unwrap(), source);
    assert_eq!(
        request(
            &mut window,
            &client,
            json!({"method":"release","revision":token})
        ),
        json!({"released":true})
    );
}

fn editable_inbox(cx: &mut TestAppContext) -> (Window<'_>, AgentClient) {
    // Keep the UI call sites on their original lines. Copy the selected
    // item as well as the array so the host's feed stays untouched.
    let candidate = OWNER.replace(
        "app.left or {}",
        concat!(
            "(function() local feed = table.clone(app.left or {}); ",
            "for i, item in feed do if item.id == state.selected then ",
            "feed[i] = table.clone(item); feed[i].preview = 'Edited' end end; ",
            "return feed end)()",
        ),
    );
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent.with_edit(OWNER, candidate, EditPermission::ApplyAndUndo);
    (
        inbox(cx, Moonframe::new("inbox").window_agent(agent)),
        client,
    )
}

#[gpui_kit::test]
fn private_preview_apply_and_undo(cx: &mut TestAppContext) {
    let (mut window, client) = editable_inbox(cx);
    let initial = avatar(&mut window);
    window.wheel("inbox", 203.);
    let scrolled = avatar(&mut window);
    assert_eq!(initial.top() - scrolled.top(), px(203.));
    window.click_at(scrolled.center());
    let focus = window.cx.update(|window, cx| window.focused(cx).unwrap());
    inspect(&mut window, scrolled);
    let row = picked_row(&window);
    assert!(row.contains(&scrolled.center()));
    let picked = request(&mut window, &client, json!({"method":"status"}));
    assert_eq!(picked["state"], "ready", "{picked}");
    assert_eq!(picked["summary"]["windows"], 1);
    let capture = picked["revision"].as_str().unwrap();
    let verify = json!({"method":"verify","revision":capture});
    let mut revision = capture.to_owned();
    for (method, success, expected, matches, current) in [
        ("preview", "previewed", "Draft: Sample", true, true),
        ("apply", "applied", "Draft: Edited", false, false),
        ("undo", "undone", "Draft: Sample", true, false),
    ] {
        let reply = request(
            &mut window,
            &client,
            json!({"method":method,"revision":revision}),
        );
        assert_eq!(reply[success], true, "{method}: {reply}");
        let next = reply["revision"].as_str().unwrap();
        assert_ne!(next, revision);
        revision = next.to_owned();
        assert_eq!(
            request(&mut window, &client, verify.clone()),
            json!({"current":current,"revision":capture,"matches":matches})
        );
        assert_eq!(picked_row(&window), row);
        // Each 64-point slot centers its row. Measure scroll from the pane.
        let center = row.center().y - window.bounds("inbox").top();
        assert_eq!(
            px((THREAD as f32 + 0.5) * 64.) - center,
            px(FIRST_SCROLL + 203.)
        );
        check_inbox(&mut window, &focus, scrolled, expected, 0);
        // Check the text GPUI actually laid out inside this row, in addition
        // to the workspace tree. Never force a refresh to make it appear.
        window.cx.read_entity(&window.app, |app, _| {
            let sink = app.inspector.recorded();
            let frame = sink.borrow();
            let text = frame
                .iter()
                .find(|placed| {
                    placed
                        .crumb
                        .label
                        .starts_with("text.conversation-list-draft ")
                        && row.contains(&placed.bounds.center())
                })
                .expect("draft in the selected row");
            assert_eq!(text.visible, text.bounds);
            let Some(crate::inspect::Pickable::Text(value)) = &text.crumb.block else {
                panic!("expected a text node");
            };
            assert_eq!(value, expected);
            eprintln!(
                "{method}: {expected} text={:?} row={row:?} avatar={scrolled:?}",
                text.bounds
            );
        });
    }
    let repeat = json!({"method":"preview","revision":capture});
    assert_eq!(
        request(&mut window, &client, repeat)["error"]["code"],
        "stale"
    );
    assert_eq!(
        fs::read_to_string(window._folder.path().join("mods/left/main.luau")).unwrap(),
        OWNER
    );
}

#[gpui_kit::test]
fn closing_main_restores_the_popouts_workspace(cx: &mut TestAppContext) {
    let (mut window, client) = editable_inbox(cx);
    window.app.update(window.cx, |app, cx| {
        app.deliver("shell", Data::from("pop"), cx)
    });
    window.settle();
    // Both windows share one built range. A competing request for the
    // first rows would make the captured draw stale.
    let handle = window
        .app
        .read_with(window.cx, |app, _| app.mod_window_handle("left").unwrap());
    let mut side = VisualTestContext::from_window(handle.into(), window.cx);
    let position = side.debug_bounds("inbox").unwrap().center();
    side.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-FIRST_SCROLL))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: Default::default(),
    });
    window.settle();
    let target = avatar(&mut window);
    window.click_at(target.center());
    inspect(&mut window, target);
    let status = json!({"method":"status"});
    let mut reply = request(&mut window, &client, status.clone());
    for method in ["preview", "apply"] {
        assert!(reply["revision"].is_string(), "before {method}: {reply}");
        let input = json!({"method":method, "revision":reply["revision"]});
        reply = request(&mut window, &client, input);
    }
    assert_eq!(reply["applied"], true, "{reply}");
    window.cx.read_entity(&window.app, |app, _| {
        let list = app.workspace.list("left", "threads").unwrap();
        assert_eq!(
            draft(&list.rows[THREAD - list.start]),
            Some("Draft: Edited")
        );
    });
    window.cx.update(|window, _| window.remove_window());
    window.cx.run_until_parked();
    assert_eq!(client.submit(status).unwrap_err(), "disconnected");
    window.cx.read_entity(&window.app, |app, cx| {
        assert!(
            cx.windows()
                .iter()
                .any(|w| w.window_id() == handle.window_id())
        );
        let list = app.workspace.list("left", "threads").unwrap();
        assert_eq!(
            draft(&list.rows[THREAD - list.start]),
            Some("Draft: Sample")
        );
    });
}

#[gpui_kit::test]
fn popout_cannot_take_the_main_windows_pick(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let mut window = inbox(cx, Moonframe::new("inbox").window_agent(agent));
    window.app.update(window.cx, |app, cx| {
        app.deliver("shell", Data::from("pop"), cx)
    });
    window.settle();
    let handle = window
        .app
        .read_with(window.cx, |app, _| app.mod_window_handle("left").unwrap());
    let mut side = VisualTestContext::from_window(handle.into(), window.cx);
    window.cx.dispatch_action(crate::actions::Inspect);
    window.settle();
    let at = side.debug_bounds("inbox").unwrap().center();
    side.simulate_mouse_move(at, None, Modifiers::none());
    side.run_until_parked();
    side.simulate_keystrokes("escape");
    window.settle();
    let status = json!({"method":"status"});
    window
        .app
        .read_with(window.cx, |app, _| assert!(!app.inspector.picking));
    assert_eq!(
        request(&mut window, &client, status.clone())["state"],
        "waiting"
    );
    window.cx.dispatch_action(crate::actions::Inspect);
    window.settle();
    side.simulate_click(at, Modifiers::none());
    window.settle();
    window.app.read_with(window.cx, |app, _| {
        assert_eq!(app.inspector.window, Some(handle.window_id()));
        let picked = app.inspector.selected.as_ref().unwrap();
        assert_eq!(
            crate::inspect::source_of(picked, &app.workspace).0,
            GRANT.owner
        );
    });
    assert_eq!(
        request(&mut window, &client, status.clone())["state"],
        "waiting"
    );
    let target = avatar(&mut window);
    inspect(&mut window, target);
    let final_status = request(&mut window, &client, status);
    assert_eq!(final_status["state"], "ready", "{final_status}");
}

#[gpui_kit::test]
fn main_window_escape_consumes_the_grant(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let mut window = inbox(cx, Moonframe::new("inbox").window_agent(agent));
    window.cx.dispatch_action(crate::actions::Inspect);
    window.settle();
    window.keys("escape");
    let status = json!({"method":"status"});
    let rejected = request(&mut window, &client, status.clone());
    assert_eq!(rejected["state"], "rejected");
    let target = avatar(&mut window);
    inspect(&mut window, target);
    assert_eq!(request(&mut window, &client, status), rejected);
}

#[gpui_kit::test]
fn session_ends_with_its_main_window(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let mut window = inbox(cx, Moonframe::new("inbox").window_agent(agent));
    let status = json!({"method":"status"});
    let target = avatar(&mut window);
    inspect(&mut window, target);
    let picked = request(&mut window, &client, status.clone());
    assert_eq!(picked["state"], "ready", "{picked}");
    window.cx.update(|_, cx| crate::open_main_window(cx));
    window.cx.run_until_parked();
    assert_eq!(
        window.cx.update(|_, cx| crate::app::main_windows(cx).len()),
        2
    );
    assert_eq!(request(&mut window, &client, status.clone()), picked);
    let pending = client.submit(status.clone()).unwrap();
    window.cx.update(|window, _| window.remove_window());
    window.cx.run_until_parked();
    assert_eq!(
        pending.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    );
    assert_eq!(client.submit(status).unwrap_err(), "disconnected");
}

#[gpui_kit::test]
fn picker_replaces_agent(cx: &mut TestAppContext) {
    let (agent, client) = WindowAgent::new(GRANT);
    let picked = Rc::new(Cell::new(false));
    let received = picked.clone();
    let launch = Moonframe::new("inbox")
        .window_agent(agent)
        .capture_on_pick(CapturePicker::new(GRANT, move |result| {
            assert_eq!(result.unwrap().owner(), GRANT.owner);
            received.set(true);
        }));
    assert_eq!(
        client.submit(json!({"method":"status"})).unwrap_err(),
        "disconnected"
    );
    let mut window = inbox(cx, launch);
    let target = avatar(&mut window);
    inspect(&mut window, target);
    assert!(picked.get());
}

#[gpui_kit::test]
fn presentation_recovery_keeps_keyboard_updates(cx: &mut TestAppContext) {
    let owner = OWNER.replace(
        "return ui.column",
        r#"return ui.column { gap="small", ui.text { "Inbox", tone="muted" }, ui.column"#,
    );
    let owner = owner.replace("        }\n    end,", "        } }\n    end,");
    let after = owner.replace("small", "large").replace("muted", "accent");
    let (agent, client) = WindowAgent::new(GRANT);
    let agent = agent.with_presentation_edit(&owner, after, EditPermission::ApplyUndoAndRecover);
    let mut window = inbox_from(cx, Moonframe::new("inbox").window_agent(agent), &owner);
    window.wheel("inbox", 203.);
    let before = avatar(&mut window);
    window.click_at(before.center());
    let focus = window.cx.update(|window, cx| window.focused(cx).unwrap());
    inspect(&mut window, before);
    let capture = request(&mut window, &client, json!({"method":"status"}));
    let send = |window: &mut Window<'_>, op: &str, previous: &Value| {
        request(
            window,
            &client,
            json!({"method":op,"revision":previous["revision"]}),
        )
    };
    let preview = send(&mut window, "preview", &capture);
    assert_eq!(preview["changed_layout"], 1, "{preview}");
    assert_eq!(preview["changed_styles"], 1);
    assert_eq!(avatar(&mut window), before);
    let applied = send(&mut window, "apply", &preview);
    assert_eq!(applied["applied"], true, "{applied}");
    let shifted = avatar(&mut window);
    assert!(shifted.top() > before.top());
    check(&mut window, &focus, shifted, "Draft: Sample", 1);
    assert_eq!(
        send(&mut window, "undo", &applied)["error"]["code"],
        "stale"
    );
    let restore = send(&mut window, "preview_recovery", &applied);
    assert_eq!(restore["previewed"], true, "{restore}");
    assert_eq!(avatar(&mut window), shifted);
    let recovered = send(&mut window, "recover", &restore);
    assert_eq!(recovered["recovered"], true, "{recovered}");
    check(&mut window, &focus, before, "Draft: Sample", 2);
    eprintln!(
        "GPUI draft before={before:?} applied={shifted:?} recovered={:?}",
        avatar(&mut window)
    );
}
