//! Off versus an installed, picking agent. Match the Rune palette workload.
use {
    crate::{
        Moonframe,
        app::{MainWindow, main_windows},
        e2e::{Natives, Registry, Root, TestAppContext, command_palette::driver, open_with_root},
    },
    gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        canvas, div, px, size,
    },
    moonframe_core::Data,
    std::{
        cell::Cell,
        rc::Rc,
        time::{Duration, Instant},
    },
};

const OWNER: &str = "shell/command-palette#demo";

#[derive(Default)]
struct Probe {
    paints: Cell<usize>,
    pending: Cell<Option<&'static str>>,
    first: Cell<Option<Instant>>,
}

struct Observed(Entity<MainWindow>, Rc<Probe>);

impl Render for Observed {
    fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
        let probe = self.1.clone();
        div().size_full().child(self.0.clone()).child(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    probe.paints.set(probe.paints.get() + 1);
                    let Some(expected) = probe.pending.get() else {
                        return;
                    };
                    let paint = Instant::now();
                    let [app] = &main_windows(cx)[..] else {
                        panic!("expected one window")
                    };
                    let app = app.read(cx);
                    let (field, text) = app.inputs.focused(window, cx).expect("query focus");
                    assert_eq!(field.owner, OWNER);
                    let child = app.workspace.slot(OWNER).unwrap().state().unwrap().unwrap();
                    if text == expected
                        && child.get("query").and_then(Data::as_str) == Some(expected)
                    {
                        probe.first.set(Some(paint));
                        probe.pending.set(None);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

fn run(cx: &mut TestAppContext, pair: usize, armed: bool) {
    let dir = driver::production_project();
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let probe = Rc::new(Probe::default());
    let mut host = driver::Host::new();
    let mut client = None;
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            if armed {
                let (agent, session) = host.arm();
                client = Some(session);
                let capture = Moonframe::new("palette")
                    .window_agent(agent)
                    .capture
                    .unwrap();
                main.update(cx, |main, cx| main.install_capture(capture, cx));
            }
            let observed = cx.new(|_| Observed(main, probe.clone()));
            Root::new(observed, window, cx)
        },
    );
    w.cx.simulate_resize(size(px(800.), px(600.)));
    w.settle();
    for letter in ["r", "u", "n"] {
        w.typed(letter);
    }
    if armed {
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
    }
    // GPUI's opening transition uses wall time even with the test executor.
    std::thread::sleep(Duration::from_millis(300));
    w.settle();
    let mut before = w.cx.read_entity(&w.app, |app, _| {
        assert_eq!(app.inspector.picking, armed);
        app.workspace.views_run()
    });
    for cycle in 0..10 {
        for (key, expected) in [("backspace", "ru"), ("n", "run")] {
            let paints = probe.paints.get();
            probe.pending.set(Some(expected));
            let start = Instant::now();
            w.cx.simulate_keystrokes(key);
            w.cx.run_until_parked();
            let ns = probe
                .first
                .take()
                .expect("no matching paint")
                .duration_since(start)
                .as_nanos();
            let after = w.cx.read_entity(&w.app, |app, _| {
                assert_eq!(app.inspector.picking, armed);
                app.workspace.views_run()
            });
            let views = after - before;
            before = after;
            assert!(views > 0);
            let draws = probe.paints.get() - paints;
            eprintln!("palette_cost,gpui,{pair},{armed},{cycle},{key},{ns},{views},{draws},0,0");
        }
    }
    // Separate the first no-input second (queued callbacks from typing)
    // from a second interval with the same focused editor at rest.
    for stage in ["palette_tail", "palette_cost"] {
        let paints = probe.paints.get();
        let mut callbacks = 0;
        for _ in 0..60 {
            w.cx.executor()
                .advance_clock(Duration::from_secs_f64(1. / 60.));
            callbacks += w.cx.update(|window, cx| window.simulate_next_frame(cx));
            w.cx.run_until_parked();
        }
        let views = w.cx.read_entity(&w.app, |app, _| {
            assert_eq!(app.inspector.picking, armed);
            assert!(app.workspace.problems().is_empty());
            app.workspace.views_run() - before
        });
        let draws = probe.paints.get() - paints;
        eprintln!("{stage},gpui,{pair},{armed},0,idle,0,{views},{draws},{callbacks},0");
        before += views;
    }
    drop(client);
}

#[gpui_kit::test]
#[ignore = "paired palette inspection costs, run in isolation"]
fn paired_input(cx: &mut TestAppContext) {
    for pair in 0..14 {
        for armed in [pair % 2 != 0, pair % 2 == 0] {
            run(&mut cx.new_app(), pair, armed);
        }
    }
}
