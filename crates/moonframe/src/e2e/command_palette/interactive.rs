#[path = "../../../examples/cairn_review/harness.rs"]
mod harness;
use {
    crate::{
        Moonframe,
        e2e::{Natives, Registry, Root, TestAppContext, open_with_root},
        inspect::Pickable,
    },
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, px, size},
    serde_json::json,
};

#[gpui_kit::test]
fn interactive_review(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = harness::project().unwrap();
    let path = dir.path().join(harness::FILE);
    let mut ws = crate::capabilities::open_for_window(dir.path(), false, None);
    ws.send(moonframe_core::SHELL, "palette", "open".into());
    let (post, mut replies) = futures::channel::mpsc::unbounded();
    let (agent, pipe) =
        harness::connect(dir.path(), move |line| post.unbounded_send(line).unwrap());
    let launch = Moonframe::new("cairn-review").window_agent(agent);
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, win, cx| {
            main.update(cx, |main, cx| {
                main.install_capture(launch.capture.unwrap(), cx)
            });
            Root::new(main, win, cx)
        },
    );
    w.cx.simulate_resize(size(px(1760.), px(1080.)));
    w.settle();
    let (events, mut reports) = w.app.update(w.cx, |app, cx| {
        app.watch_source_reload(path.clone(), cx).unwrap()
    });
    let last_reload = std::cell::Cell::new(0);
    harness::journey(
        &mut w,
        &path,
        pipe,
        |w, _| {
            w.cx.foreground_executor()
                .clone()
                .block_test(replies.next())
                .unwrap()
        },
        |w, text| w.typed(text),
        |w| {
            let (_, _, _, frame, reload) =
                w.cx.foreground_executor()
                    .clone()
                    .block_test(reports.next())
                    .unwrap();
            assert_eq!(reload, moonframe_core::ShellReload::Full);
            assert!(events.try_iter().any(|p| p == path));
            w.settle();
            last_reload.set(frame);
        },
        |w, query, label| {
            w.cx.update(|win, cx| {
                let app = w.app.read(cx);
                let (field, text) = app.inputs.focused(win, cx).expect("focused palette");
                assert_eq!(field.owner, harness::OWNER);
                assert_eq!(text, query);
                harness::check(&app.workspace, query);
            });
            w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
            w.settle();
            let sample = w.cx.read_entity(&w.app, |app, _| {
                // The inspector counts frames only while recording is enabled.
                assert!(app.inspector.frame() > last_reload.get());
                let sink = app.inspector.recorded();
                let placed = sink.borrow();
                let mut hits = placed
                    .iter()
                    .filter(|n| matches!(&n.crumb.block, Some(Pickable::Text(t)) if t == label));
                let b = hits.next().expect("visible label").visible;
                assert!(hits.next().is_none());
                json!({
                    "label": label, "query_bytes": query.len(), "focused": true,
                    "visible": [f32::from(b.left()), f32::from(b.top()),
                        f32::from(b.size.width), f32::from(b.size.height)],
                    "draw": app.inspector.frame()
                })
            });
            w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
            w.settle();
            sample
        },
    );
}
