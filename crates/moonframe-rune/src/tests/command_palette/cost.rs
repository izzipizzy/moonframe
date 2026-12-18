//! Off versus an installed, picking agent. Match the GPUI palette workload.
use {
    crate::{
        Moonframe, Ui, on_key, poll,
        tests::{
            FRAME,
            command_palette::{driver, press},
            settle, shows,
        },
        view,
    },
    moonframe_core::{Data, SHELL},
    rune::{Env, Key, KeyEvent, Mods, Runtime},
    std::{sync::mpsc, time::Instant},
};

const OWNER: &str = "shell/command-palette#demo";

fn check(window: &Runtime<Ui>, armed: bool, expected: &str) -> usize {
    assert_eq!(window.state.inspecting.asker.is_some(), armed);
    assert_eq!(window.state.window_agent.is_some(), armed);
    let fields = window.state.fields.borrow();
    let input = &fields["shell/command-palette#demo:query"].edit;
    assert!(input.focused);
    assert_eq!(input.text, expected);
    let ws = window.state.workspace();
    let state = ws.slot(OWNER).unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("query").and_then(Data::as_str), Some(expected));
    ws.views_run()
}

fn run(pair: usize, armed: bool) {
    let dir = driver::production_project();
    let mut host = driver::Host::new();
    let mut ui = Ui::open(dir.path().to_owned(), None);
    let (post, wakes) = mpsc::channel();
    let _client = armed.then(|| {
        let (agent, client) = host.arm();
        Moonframe::new("palette")
            .window_agent(agent)
            .configure_capture(&mut ui);
        ui.install_agent(move |drain| {
            let _ = post.send(drain);
        });
        client
    });
    let mut window = Runtime::new(ui, view, (800., 600.), Env::new(true, 1.));
    window.on_key = Some(on_key);
    window.poll = Some(poll);
    settle(&mut window);
    for letter in ["r", "u", "n"] {
        press(&mut window, Key::Text(letter.into()));
    }
    if armed {
        window.update(|ui, _| ui.inspect_for(SHELL));
    }
    settle(&mut window);
    assert!(shows(&window, "Save first"));
    let mut before = check(&window, armed, "run");
    for cycle in 0..10 {
        for (name, key, expected) in [
            ("backspace", Key::Backspace, "ru"),
            ("n", Key::Text("n".into()), "run"),
        ] {
            let event = KeyEvent {
                key,
                mods: Mods::default(),
            };
            let commits = window.stats.commits;
            let start = Instant::now();
            window.key(event);
            window.frame(FRAME);
            let ns = start.elapsed().as_nanos();
            let draws = window.stats.commits - commits;
            let after = check(&window, armed, expected);
            let views = after - before;
            before = after;
            assert!(views > 0 && draws > 0);
            eprintln!("palette_cost,rune,{pair},{armed},{cycle},{name},{ns},{views},{draws},0,0");
        }
    }

    // Step the simulated clock. Count commits separately from requests
    // for another animation frame and samples with a pending deadline.
    // Separate the first no-input second (queued callbacks from typing)
    // from a second interval with the same focused editor at rest.
    for stage in ["palette_tail", "palette_cost"] {
        let commits = window.stats.commits;
        let mut requests = 0;
        let mut deadlines = 0;
        for _ in 0..60 {
            requests += usize::from(window.frame(FRAME));
            deadlines += usize::from(window.wake_deadline().is_some());
        }
        let views = check(&window, armed, "run") - before;
        let draws = window.stats.commits - commits;
        assert!(window.state.workspace().problems().is_empty());
        assert!(wakes.try_recv().is_err());
        eprintln!("{stage},rune,{pair},{armed},0,idle,0,{views},{draws},{requests},{deadlines}");
        before += views;
    }
    window.update(Ui::close_agent);
}

#[test]
#[ignore = "paired palette inspection costs, run in isolation"]
fn paired_input() {
    for pair in 0..14 {
        for armed in [pair % 2 != 0, pair % 2 == 0] {
            run(pair, armed);
        }
    }
}
