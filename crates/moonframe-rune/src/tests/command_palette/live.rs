mod study {
    use crate::tests::command_palette::driver::ReviewWindow;
    include!("../../../../moonframe/src/e2e/palette_live.rs");
}
use {
    crate::{
        Moonframe, Ui, poll,
        tests::{FRAME, click_at, settle},
        view, watch,
    },
    rune::{Env, Runtime},
    serde_json::json,
    std::{
        cell::Cell,
        sync::{Arc, mpsc},
    },
    study::{Phase, Review},
};

fn visible(w: &Runtime<Ui>, label: &str) -> [f32; 4] {
    let elements = w.elements();
    let mut drawn = elements
        .iter()
        .filter(|el| el.text.as_deref() == Some(label) && !el.exiting && el.opacity > 0.);
    let hit = drawn.next().unwrap_or_else(|| panic!("missing {label}"));
    assert!(drawn.next().is_none());
    let [x, y, width, height] = hit.visible;
    assert!(
        width > 0.
            && height > 0.
            && x >= 0.
            && y >= 0.
            && x + width <= 1760.
            && y + height <= 1080.
    );
    hit.visible
}

#[test]
#[ignore = "requires frozen client driver"]
fn live_review() {
    let (dir, source) = study::project();
    let ui = Ui::open(dir.path().to_owned(), None);
    let mut window = Runtime::new(ui, view, (1760., 1080.), Env::new(true, 1.));
    window.poll = Some(poll);
    window.update(|ui, _| study::start(&mut ui.workspace_mut()));
    settle(&mut window);
    let mut undo = None;
    for phase in [Phase::Refuse, Phase::Apply, Phase::Undo] {
        if phase == Phase::Undo {
            window.update(|ui, _| study::search(&mut ui.workspace_mut(), phase.query()));
            settle(&mut window);
        }
        let (agent, client, queue) = study::arm(&source, undo.take());
        Moonframe::new("tally")
            .window_agent(agent)
            .configure_capture(&mut window.state);
        let (post, wakes) = mpsc::channel();
        window.state.install_agent(move |drain| {
            let _ = post.send(drain);
        });
        window.update(|ui, _| ui.inspect_for(moonframe_core::SHELL));
        settle(&mut window);
        let hit = visible(&window, phase.before());
        click_at(&mut window, hit);
        let (post, events) = mpsc::channel();
        window.state.watching = Some(
            watch::watching(
                &window.state,
                Arc::new(move || {
                    let _ = post.send(());
                }),
            )
            .unwrap(),
        );
        let changed = Cell::new(false);
        let review = Review {
            phase,
            root: dir.path(),
            source: &source,
            queue,
        };
        undo = review.run(
            &mut window,
            |w, r| {
                let reply = client.submit(r).unwrap();
                assert!(!w.update_if(wakes.try_recv().unwrap()));
                reply.try_recv().unwrap()
            },
            |w| {
                let pending = w.state.watching.as_ref().unwrap().full_pending();
                let commits = w.stats.commits;
                w.frame(FRAME);
                if pending {
                    assert!(w.stats.commits > commits);
                    changed.set(true);
                }
            },
            |_| changed.get() && events.try_recv().is_ok(),
            |w, label| {
                settle(w);
                json!({"commit":w.stats.commits,"visible":visible(w,label)})
            },
        );
        window.state.watching = None;
        window.update(Ui::close_agent);
        settle(&mut window);
    }
}
