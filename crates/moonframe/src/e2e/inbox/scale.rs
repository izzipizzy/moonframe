#[path = "../../../examples/review/scale.rs"]
mod study;
use {
    crate::{
        Moonframe,
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
        inspect::Pickable,
    },
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, px, size},
};

#[gpui_kit::test]
#[ignore = "isolated scale study, see plans/review-scale.md"]
fn review_scale(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let case = study::Case::current();
    let dir = case.project();
    let path = dir.path().join(study::FILE);
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let (post, mut replies) = futures::channel::mpsc::unbounded();
    let (agent, pipe) = case.connect(dir.path(), move |line| post.unbounded_send(line).unwrap());
    let launch = Moonframe::new("inbox-review").window_agent(agent);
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
    let bounds = |w: &mut Window<'_>, label: &str| {
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let result = w.cx.read_entity(&w.app, |app, _| {
            let sink = app.inspector.recorded();
            let placed = sink.borrow();
            let mut hits = placed
                .iter()
                .filter(|n| matches!(&n.crumb.block,Some(Pickable::Text(t)) if t==label));
            let b = hits.next().expect("visible text").visible;
            assert!(hits.next().is_none());
            assert!(b.size.width > px(0.) && b.size.height > px(0.));
            b
        });
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        result
    };
    case.journey(
        &mut w,
        (&path, pipe),
        |w, _| {
            w.cx.foreground_executor()
                .clone()
                .block_test(replies.next())
                .unwrap()
        },
        |w, name| {
            let b = bounds(w, name);
            w.click_at(b.center());
            w.settle();
        },
        |w| {
            let (_, _, _, _, reload) =
                w.cx.foreground_executor()
                    .clone()
                    .block_test(reports.next())
                    .unwrap();
            assert_eq!(reload, moonframe_core::ShellReload::Full);
            assert!(events.try_iter().any(|p| p == path));
            w.settle();
        },
        |w, selected, prefix| {
            w.cx.read_entity(&w.app, |app, _| {
                case.check(&app.workspace, selected, prefix)
            })
        },
    );
}
