//! A real inspector pick, guest-independent GPUI events and the OS source watcher.
#[path = "../files_vision.rs"]
mod driver;

use {
    crate::{
        Moonframe,
        e2e::{Natives, Registry, Root, TestAppContext, Window, folder, open_with_root},
        inspect::Pickable,
    },
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, FocusHandle, Pixels, Point, point, px},
    moonframe_core::{ShellReload, Workspace},
    std::time::{Duration, Instant},
};

fn observe(w: &mut Window<'_>, focus: &FocusHandle, newer: bool, sizes: bool) -> Point<Pixels> {
    let pane = w.bounds("pane");
    assert_eq!(pane.size.width, px(239.));
    w.cx.update(|window, cx| {
        assert!(focus.is_focused(window));
        let app = w.app.read(cx);
        driver::state(&app.workspace, newer);
        let recorded = app.inspector.recorded();
        let elements = recorded.borrow();
        let label = |name: &str| {
            let mut matches = elements.iter().filter(
                |node| matches!(&node.crumb.block, Some(Pickable::Text(text)) if text == name),
            );
            let node = matches.next()?;
            assert!(matches.next().is_none());
            assert_eq!(node.visible.intersect(&pane), node.bounds);
            assert!(node.visible.size.width > px(0.) && node.visible.size.height > px(0.));
            Some(node.visible.center())
        };
        let main = label("main.rs").unwrap();
        assert_eq!(label("12 KB").is_some(), sizes);
        assert_eq!(label("notes.txt").is_some(), newer);
        assert_eq!(label("case.rs").is_some(), newer);
        main
    })
}

#[gpui_kit::test]
fn explain_preview_and_undo(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = driver::project(folder(driver::SHELL));
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("files", driver::files());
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
    w.settle();
    let pane = w.bounds("pane");
    w.click_at(point(pane.center().x, pane.top() + px(44.)));
    let focus = w.cx.update(|win, cx| win.focused(cx).unwrap());
    w.keys("down down down enter");
    let mut previous = None;
    for undo in [false, true] {
        if undo {
            // Navigate from the filter, preserving focus. A raw Return
            // avoids the synthetic IME newline added by simulate_keystrokes.
            for key in ["down", "enter", "down", "down", "enter", "up", "enter"] {
                w.cx.simulate_event(gpui_kit::KeyDownEvent {
                    keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                });
                w.settle();
            }
        }
        let (session, agent, client) = driver::Session::arm(previous.take());
        let launch = Moonframe::new("files").window_agent(agent);
        main.update(w.cx, |main, cx| {
            main.install_capture(launch.capture.unwrap(), cx)
        });
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let position = observe(&mut w, &focus, undo, undo);
        w.click_at(position);
        let picked = w.cx.read_entity(&w.app, |app, _| {
            assert!(!app.inspector.picking);
            let report =
                crate::inspect::report(app.inspector.selected.as_ref().unwrap(), &app.workspace);
            assert!(
                report.contains(if undo {
                    "239 >= 220 pt"
                } else {
                    "239 < 240 pt"
                }),
                "{report}"
            );
            app.inspector.frame()
        });
        let ask = |w: &mut Window<'_>, request| {
            let reply = client.submit(request).unwrap();
            w.cx.run_until_parked();
            reply.try_recv().unwrap()
        };
        let proposal = session.propose(|req| ask(&mut w, req));
        w.app.update(w.cx, |app, cx| {
            assert_eq!(picked, app.inspector.frame(), "client triggered redraw");
            app.toggle_inspect(cx);
        });
        w.settle();
        observe(&mut w, &focus, undo, undo);
        let root = w._folder.path();
        let path = root.join(driver::FILE);
        let (events, mut reports) = w.app.update(w.cx, |app, cx| {
            app.watch_source_reload(path.clone(), cx).unwrap()
        });
        let start = Instant::now();
        let (written, next) =
            w.cx.read_entity(&w.app, |app, _| session.publish(root, &app.workspace));
        previous = next;
        let deadline = Instant::now() + Duration::from_secs(5);
        while events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            != path
        {}
        let foreground = w.cx.foreground_executor().clone();
        let (_, _, _, before, result) = foreground.block_test(reports.next()).unwrap();
        assert_eq!(result, ShellReload::Full);
        w.settle();
        observe(&mut w, &focus, undo, !undo);
        w.cx.read_entity(&w.app, |app, _| {
            assert!(app.inspector.frame() > before);
            driver::confirm(&app.workspace, written);
        });
        eprintln!(
            "vision_draw,GPUI,undo={undo},settled_us={}",
            start.elapsed().as_micros()
        );
        driver::verify(&proposal, |req| ask(&mut w, req));
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
    }
    w.keys("down");
    w.cx.read_entity(&w.app, |app, _| driver::after_down(&app.workspace));
}
