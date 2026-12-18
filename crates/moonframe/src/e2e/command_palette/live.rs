mod study {
    use crate::e2e::command_palette::driver::ReviewWindow;
    include!("../palette_live.rs");
}
use {
    crate::{
        Moonframe,
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
        inspect::Pickable,
    },
    futures::{FutureExt as _, StreamExt as _},
    gpui_kit::{AppContext as _, px, size},
    serde_json::json,
    study::{Phase, Review},
};

#[gpui_kit::test]
#[ignore = "requires frozen client driver"]
fn live_review(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (dir, source) = study::project();
    let mut ws = crate::capabilities::open_for_window(dir.path(), false, None);
    study::start(&mut ws);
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
    w.cx.simulate_resize(size(px(1760.), px(1080.)));
    w.settle();
    let root = w._folder.path().to_owned();
    let path = root.join(study::FILE);
    let point = |w: &Window<'_>, label: &str| {
        w.cx.read_entity(&w.app, |app, _| {
            let sink = app.inspector.recorded();
            let placed = sink.borrow();
            let mut hits = placed
                .iter()
                .filter(|n| matches!(&n.crumb.block,Some(Pickable::Text(t)) if t==label));
            let hit = hits.next().unwrap_or_else(|| panic!("missing {label}"));
            assert!(hits.next().is_none());
            let b = hit.visible;
            assert!(
                b.size.width > px(0.)
                    && b.size.height > px(0.)
                    && b.left() >= px(0.)
                    && b.top() >= px(0.)
                    && b.right() <= px(1760.)
                    && b.bottom() <= px(1080.)
            );
            b
        })
    };
    let mut undo = None;
    for phase in [Phase::Refuse, Phase::Apply, Phase::Undo] {
        if phase == Phase::Undo {
            w.app.update(w.cx, |app, cx| {
                study::search(&mut app.workspace, phase.query());
                cx.notify();
            });
            w.settle();
        }
        let (agent, client, queue) = study::arm(&source, undo.take());
        let launch = Moonframe::new("tally").window_agent(agent);
        main.update(w.cx, |main, cx| {
            main.install_capture(launch.capture.unwrap(), cx)
        });
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let hit = point(&w, phase.before());
        w.click_at(hit.center());
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let (events, mut reports) = w.app.update(w.cx, |app, cx| {
            app.watch_source_reload(path.clone(), cx).unwrap()
        });
        let review = Review {
            phase,
            root: &root,
            source: &source,
            queue,
        };
        undo = review.run(
            &mut w,
            |w, r| {
                let reply = client.submit(r).unwrap();
                w.cx.run_until_parked();
                reply.try_recv().unwrap()
            },
            |w| {
                w.cx.executor()
                    .advance_clock(std::time::Duration::from_millis(2));
                w.cx.run_until_parked();
            },
            |w| {
                let Some(Some((_, _, _, frame, reload))) = reports.next().now_or_never() else {
                    return false;
                };
                assert_eq!(reload, moonframe_core::ShellReload::Full);
                assert!(events.try_iter().any(|p| p == path));
                w.settle();
                w.cx.read_entity(&w.app, |app, _| assert!(app.inspector.frame() > frame));
                true
            },
            |w, label| {
                let b = point(w, label);
                let draw = w.cx.read_entity(&w.app, |app, _| app.inspector.frame());
                json!({"draw":draw,"visible":[f32::from(b.left()),f32::from(b.top()),f32::from(b.size.width),f32::from(b.size.height)]})
            },
        );
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
    }
}
