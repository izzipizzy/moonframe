mod study {
    use crate::e2e::command_palette::driver::ReviewWindow;
    include!("../palette_mounted.rs");
}
use {
    crate::{
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
        inspect::Pickable,
    },
    futures::StreamExt as _,
    gpui_kit::{AppContext as _, px, size},
    serde_json::json,
    study::Phase,
};

#[gpui_kit::test]
fn mounted_review(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = study::project();
    let mut ws = crate::capabilities::open_for_window(dir.path(), false, None);
    study::start(&mut ws);

    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        Root::new,
    );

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
    for phase in study::phases() {
        if phase == Phase::Undo {
            w.app.update(w.cx, |app, cx| {
                study::search(&mut app.workspace, phase);
                cx.notify();
            });
            w.settle();
        }
        let capture = w.app.update(w.cx, |app, cx| {
            let capture = study::arm(&mut app.workspace);
            app.toggle_inspect(cx);
            capture
        });
        w.settle();
        let hit = point(&w, phase.before());
        w.click_at(hit.center());
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let (events, mut reports) = w.app.update(w.cx, |app, cx| {
            app.watch_source_reload(path.clone(), cx).unwrap()
        });

        let start = std::time::Instant::now();
        let approved = study::review(&mut w, &root, "gpui", phase, capture());
        let mut reopened = false;
        if approved {
            let (_, _, _, frame, reload) =
                w.cx.foreground_executor()
                    .clone()
                    .block_test(reports.next())
                    .unwrap();
            assert_eq!(reload, moonframe_core::ShellReload::Full);
            assert!(events.try_iter().any(|p| p == path));
            w.app.update(w.cx, |app, cx| {
                reopened = study::reopen(&mut app.workspace, phase);
                cx.notify();
            });
            w.settle();
            w.cx.read_entity(&w.app, |app, _| assert!(app.inspector.frame() > frame));
        }
        let (revision, draw) = w.cx.read_entity(&w.app, |app, _| {
            (
                study::loaded(&app.workspace, phase, approved),
                app.inspector.frame(),
            )
        });
        let label = if approved {
            phase.after()
        } else {
            phase.before()
        };
        let b = point(&w, label);
        eprintln!(
            "mounted_draw {}",
            json!({"label":label,"revision":revision,"before":[f32::from(hit.left()),f32::from(hit.top()),f32::from(hit.size.width),f32::from(hit.size.height)],"visible":[f32::from(b.left()),f32::from(b.top()),f32::from(b.size.width),f32::from(b.size.height)],"reopened":reopened,"draw":draw,"through_draw_us":start.elapsed().as_micros()})
        );
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        if phase == Phase::Apply && !approved {
            break;
        }
    }
}
