#[expect(
    dead_code,
    reason = "reuse the mounted fixture without its synchronous driver or relay"
)]
mod study {
    use crate::e2e::command_palette::driver::ReviewWindow;
    include!("../palette_mounted.rs");
    include!("../palette_worker.rs");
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
fn worker_review(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = study::project();
    let mut ws = crate::capabilities::open_for_window(dir.path(), false, None);
    study::open(&mut ws);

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
    for letter in ["z", "z", "q"] {
        w.typed(letter);
    }
    for (phase, stale) in study::STEPS {
        if phase == Phase::Undo {
            w.typed("-more");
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
        let approved = study::worker(&mut w, &root, (phase, stale), capture(), |w| {
            w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
            w.settle();
            w.typed("x");
            w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
            w.settle();
        });

        if approved {
            let (_, _, _, frame, reload) =
                w.cx.foreground_executor()
                    .clone()
                    .block_test(reports.next())
                    .unwrap();
            assert_eq!(reload, moonframe_core::ShellReload::Full);
            assert!(events.try_iter().any(|p| p == path));
            w.cx.read_entity(&w.app, |app, _| study::assert_open(&app.workspace));
            w.settle();
            w.cx.read_entity(&w.app, |app, _| assert!(app.inspector.frame() > frame));
        }
        let (revision, draw) = w.cx.read_entity(&w.app, |app, _| {
            study::assert_open(&app.workspace);
            (
                study::loaded(&app.workspace, phase, approved),
                app.inspector.frame(),
            )
        });
        w.cx.update(|win, cx| {
            let app = w.app.read(cx);
            let (field, text) = app.inputs.focused(win, cx).expect("focused palette");
            assert_eq!(field.owner, "palette/command-palette#main");
            assert_eq!(text, study::expected(phase));
        });
        let label = if approved {
            phase.after()
        } else {
            phase.before()
        };
        let b = point(&w, label);
        eprintln!(
            "worker_draw {}",
            json!({"label":label,"revision":revision,"before":[f32::from(hit.left()),f32::from(hit.top()),f32::from(hit.size.width),f32::from(hit.size.height)],"visible":[f32::from(b.left()),f32::from(b.top()),f32::from(b.size.width),f32::from(b.size.height)],"open":true,"focused":true,"draw":draw,"through_draw_us":start.elapsed().as_micros()})
        );
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
    }
}
