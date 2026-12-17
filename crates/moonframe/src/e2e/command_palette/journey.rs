//! One native session. Only the test operator knows where to click.
//! The fresh proposal client communicates through the installed agent.
#[cfg(unix)]
#[path = "interactive.rs"]
mod interactive;
#[path = "live.rs"]
mod live;
#[path = "mounted.rs"]
mod mounted;
#[path = "worker.rs"]
mod worker;
use crate::e2e::command_palette::driver;

use {
    crate::{
        Moonframe,
        app::MainWindow,
        e2e::{
            Natives, Registry, Root, TestAppContext, Window,
            command_palette::review::{
                self, Expected, Observed, Paints, START, UNDONE, key, settled,
            },
            open_with_root,
        },
        inspect::Pickable,
    },
    driver::Host,
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, Entity, FocusHandle, px, size},
    moonframe_core::ShellReload,
    serde_json::Value,
    std::{
        cell::RefCell,
        rc::Rc,
        time::{Duration, Instant},
    },
};

const ARM: &str = "journey";
const APPLIED: Expected = Expected {
    detail: "Unavailable: Save first",
    ..START
};
const FLIPPED: Expected = Expected {
    detail: "Unavailable: Needs sync",
    ..review::FLIPPED
};
const EDITED: Expected = Expected {
    detail: FLIPPED.detail,
    ..UNDONE
};

// Only report the synthetic fixture's roles and action flags. The debug
// tree can also include element IDs, source paths and text from other rows.
fn accessibility(w: &mut Window<'_>, stage: &str, detail: &str) {
    w.cx.update(|win, _| {
        assert!(win.is_a11y_active());
        let tree: Value = serde_json::from_str(&win.debug_a11y_tree_json().unwrap()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let mut saw_a = false;
        let mut saw_b = false;
        for node in nodes.values() {
            let aria = &node["aria"];
            if aria["role"] != "Button" {
                continue;
            }
            let label = aria["label"].as_str().unwrap_or_default();
            let click = aria["on_action"].as_array().is_some_and(|a| a.iter().any(|v| v == "Click"));
            if label.starts_with("Run A") {
                assert!(click, "enabled command lacks a click");
                saw_a = true;
            } else if label.starts_with("Run B") {
                assert!(!click, "disabled command advertised a click");
                assert_eq!(label, format!("Run B {detail}"));
                saw_b = true;
            }
        }
        assert!(saw_a && saw_b, "missing command button at {stage}");
        eprintln!("journey_gpui_access,{stage},a_button_click=true,b_button=true,b_reason=true,b_click=false");
    });
}

impl driver::ReviewWindow for Window<'_> {
    fn read_review<R>(&mut self, read: impl FnOnce(&moonframe_core::Workspace) -> R) -> R {
        self.cx
            .read_entity(&self.app, |app, _| read(&app.workspace))
    }
}

struct Session {
    main: Entity<MainWindow>,
    focus: FocusHandle,
    paints: Rc<RefCell<Paints>>,
    host: Host,
}

impl Session {
    fn change(&mut self, w: &mut Window<'_>, undo: bool) {
        let (stage, before, after) = if undo {
            ("undo", EDITED, UNDONE)
        } else {
            ("apply", START, APPLIED)
        };
        let (agent, client) = self.host.arm();
        let launch = Moonframe::new("palette").window_agent(agent);
        self.main.update(w.cx, |main, cx| {
            main.install_capture(launch.capture.unwrap(), cx)
        });
        // A fresh frame stamps the armed pick, even when the inspector
        // was already open before this new session.
        w.app.update(w.cx, |app, cx| {
            assert!(app.inspector.picking);
            cx.notify();
        });
        let previous = settled(w, &self.focus, ARM, &format!("{stage}-armed"), before);
        if undo {
            accessibility(w, "edited", before.detail);
        }
        let point = w.cx.read_entity(&w.app, |app, _| {
            let sink = app.inspector.recorded();
            let placed = sink.borrow();
            let mut hits = placed.iter().filter(
                |node| matches!(&node.crumb.block, Some(Pickable::Text(t)) if t == before.detail),
            );
            let hit = hits.next().expect("reason text");
            assert!(hits.next().is_none());
            hit.visible.center()
        });
        w.click_at(point);
        let picked = w.cx.read_entity(&w.app, |app, _| {
            let selected = app.inspector.selected.as_ref().expect("native pick");
            assert!(matches!(&selected.crumb.block, Some(Pickable::Text(t)) if t == before.detail));
            assert!(!app.inspector.picking);
            app.inspector.frame()
        });
        let ask = |w: &mut Window<'_>, request| {
            let reply = client.submit(request).unwrap();
            w.cx.run_until_parked();
            reply.try_recv().unwrap()
        };
        self.host.propose(undo, |request| ask(w, request));
        w.cx.read_entity(&w.app, |app, _| {
            assert_eq!(picked, app.inspector.frame(), "proposal caused a redraw");
            review::receipts(&app.workspace, 0, "");
        });
        eprintln!("journey_gpui_pick,{stage},frame={picked},proposal_redraws=0");
        // Dismiss the selected card and continue recording the palette.
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        assert_eq!(
            settled(w, &self.focus, ARM, &format!("{stage}-proposed"), before),
            previous
        );
        let root = w._folder.path().to_owned();
        let path = root.join("components/command-palette.luau");
        let (events, mut reports) = w.app.update(w.cx, |app, cx| {
            app.watch_source_reload(path.clone(), cx).unwrap()
        });
        self.paints.borrow_mut().focus = Some(self.focus.clone());
        let start = Instant::now();
        self.host.publish(&root, w, undo, |host, w| {
            host.verify(undo, "queued", false, |request| ask(w, request));
        });
        let receipt = Instant::now();
        self.host
            .verify(undo, "written", false, |request| ask(w, request));
        let deadline = receipt + Duration::from_secs(5);
        while events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            != path
        {}
        let foreground = w.cx.foreground_executor().clone();
        let (event, begin, end, number, outcome) = foreground.block_test(reports.next()).unwrap();
        w.cx.run_until_parked();
        let frames = self.paints.take().frames;
        let (observed, first) = frames
            .iter()
            .find(|(_, f)| f.number > number)
            .expect("watcher paint");
        assert_eq!(outcome, ShellReload::Full);
        assert_eq!(first.number, number + 1);
        assert!(
            start <= event
                && event <= begin
                && receipt <= begin
                && begin <= end
                && end <= *observed
        );
        let loaded =
            w.cx.read_entity(&w.app, |app, _| self.host.loaded(&app.workspace));
        self.host
            .verify(undo, "loaded", false, |request| ask(w, request));
        first.check(ARM, &format!("{stage}-first"), after);
        loaded.drawn();
        self.host
            .verify(undo, "loaded", true, |request| ask(w, request));
        let current = settled(w, &self.focus, ARM, &format!("{stage}-settled"), after);
        assert_ne!(current, previous);
        let us = |at: Instant| (at - start).as_micros();
        eprintln!(
            "journey_gpui_us,{stage},before={number},publish={},event={},begin={},end={},paint={},settled={}",
            us(receipt),
            us(event),
            us(begin),
            us(end),
            us(*observed),
            us(Instant::now())
        );
        accessibility(w, stage, after.detail);
    }
}

#[gpui_kit::test]
fn pick_to_undo(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = driver::production_project();
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let paints = Rc::new(RefCell::new(Paints::default()));
    let mut entity = None;
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            entity = Some(main.clone());
            let observed = cx.new(|_| Observed(main, paints.clone()));
            Root::new(observed, window, cx)
        },
    );
    w.cx.simulate_resize(size(px(900.), px(700.)));
    w.cx.simulate_accessibility_activation();
    w.settle();
    let mut session = Session {
        main: entity.unwrap(),
        focus: w
            .cx
            .update(|win, cx| win.focused(cx).expect("query autofocus")),
        paints,
        host: Host::new(),
    };
    let focus = session.focus.clone();
    w.typed("run");
    w.keys("down");
    w.cx.dispatch_action(crate::actions::Inspect);
    settled(&mut w, &focus, ARM, "initial", START);
    accessibility(&mut w, "initial", START.detail);
    key(&mut w, ARM, "enter", 0);
    session.change(&mut w, false);
    key(&mut w, ARM, "enter", 0);
    settled(&mut w, &focus, ARM, "disabled-return", APPLIED);
    w.app.update(w.cx, |app, cx| {
        driver::flip(&mut app.workspace);
        cx.notify();
    });
    settled(&mut w, &focus, ARM, "reordered", FLIPPED);
    key(&mut w, ARM, "backspace", 0);
    session.change(&mut w, true);
    key(&mut w, ARM, "enter", 0);
    settled(&mut w, &focus, ARM, "undo-disabled-return", UNDONE);
    key(&mut w, ARM, "down", 0);
    settled(&mut w, &focus, ARM, "enabled", Expected {
        cursor: "a",
        index: 2,
        ..UNDONE
    });
    key(&mut w, ARM, "enter", 1);
    w.settle();
    w.cx.update(|win, cx| {
        let app = w.app.read(cx);
        assert!(focus.is_focused(win));
        assert_eq!(app.inputs.focused(win, cx).unwrap().1, "");
        review::receipts(&app.workspace, 1, "a");
        eprintln!("journey_gpui_return,focus=same,query=empty,receipts=1,last=a");
    });
}

#[gpui_kit::test]
fn authorized_site(cx: &mut TestAppContext) {
    use driver::site;
    cx.executor().allow_parking();
    let dir = site::project(site::SOURCE);
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let mut entity = None;
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            entity = Some(main.clone());
            Root::new(main, window, cx)
        },
    );
    let main = entity.unwrap();
    let mut host = Host::job();
    let root = w._folder.path().to_owned();
    let path = root.join(site::FILE);
    let point = |w: &Window<'_>, label: &str| {
        w.cx.read_entity(&w.app, |app, _| {
            let sink = app.inspector.recorded();
            let placed = sink.borrow();
            let mut hits = placed
                .iter()
                .filter(|n| matches!(&n.crumb.block,Some(Pickable::Text(t)) if t==label));
            let hit = hits.next().unwrap_or_else(|| panic!("missing {label}"));
            assert!(hits.next().is_none());
            hit.visible.center()
        })
    };
    w.settle();
    for (undo, before, after, count) in [
        (false, "Queue task", "Schedule job", "Pending 0"),
        (true, "Schedule job", "Queue task", "Pending 1"),
    ] {
        let (agent, client) = host.arm();
        let launch = Moonframe::new("jobs").window_agent(agent);
        main.update(w.cx, |main, cx| {
            main.install_capture(launch.capture.unwrap(), cx)
        });
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let pick = point(&w, before);
        w.click_at(pick);
        let ask = |w: &mut Window<'_>, request| {
            let answer = client.submit(request).unwrap();
            w.cx.run_until_parked();
            answer.try_recv().unwrap()
        };
        host.propose(undo, |r| ask(&mut w, r));
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let (events, mut reports) = w.app.update(w.cx, |app, cx| {
            app.watch_source_reload(path.clone(), cx).unwrap()
        });
        let start = Instant::now();
        host.publish(&root, &mut w, undo, |host, w| {
            host.verify(undo, "queued", false, |r| ask(w, r))
        });
        host.verify(undo, "written", false, |r| ask(&mut w, r));
        let deadline = Instant::now() + Duration::from_secs(5);
        while events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            != path
        {}
        let (_, _, _, frame, outcome) =
            w.cx.foreground_executor()
                .clone()
                .block_test(reports.next())
                .unwrap();
        assert_eq!(outcome, ShellReload::Full);
        w.settle();
        let loaded =
            w.cx.read_entity(&w.app, |app, _| host.loaded(&app.workspace));
        host.verify(undo, "loaded", false, |r| ask(&mut w, r));
        let click = point(&w, after);
        let _ = point(&w, count);
        let draw = w.cx.read_entity(&w.app, |app, _| app.inspector.frame());
        assert!(draw > frame);
        eprintln!(
            "site_gpui,undo={undo},pre_reload={frame},checked_draw={draw},review_to_check_us={},state={count}",
            start.elapsed().as_micros()
        );
        loaded.drawn();
        host.verify(undo, "loaded", true, |r| ask(&mut w, r));
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        w.click_at(click);
        w.cx.read_entity(&w.app, |app, _| {
            let state = app
                .workspace
                .slot(site::OWNER)
                .unwrap()
                .state()
                .unwrap()
                .unwrap();
            assert_eq!(
                state.get("count").and_then(moonframe_core::Data::as_i64),
                Some(if undo {
                    2
                } else {
                    1
                })
            );
        });
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), site::SOURCE);
}
