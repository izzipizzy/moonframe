//! One files provider, two headless Rune windows and a late pre-restart wake.
use {
    crate::{
        Ui, poll,
        tests::{FRAME, click_at, folder, rect_of},
        view,
    },
    moonframe_core::{SHELL, perf::ProviderInput},
    moonframe_providers::{Event, Natives, Providers},
    rune::{Env, Runtime},
    std::{
        collections::BTreeMap,
        fs,
        sync::{Arc, mpsc},
        time::Duration,
    },
    tracing_subscriber::{Layer, layer::SubscriberExt},
};

fn source(dir: &str, closed: &str) -> String {
    r#"local dir = "DIR"
    return mod {
        update = function(_, msg)
            return nil, {{to="provider:files", msg={owner=msg, open=msg}}}
        end,
        view = function(_, app)
            local rows = app.files and app.files.dirs[dir]
            return ui.button {if rows then rows[1].name else "CLOSED", msg=dir}
        end,
    }"#
    .replace("DIR", dir)
    .replace("CLOSED", closed)
}

// The old packet must stay intact until the host drains it. Observe its
// identity at rejection and match both dispatches to their Luau senders.
type Fields = BTreeMap<&'static str, String>;
struct Interactions(mpsc::Sender<Fields>);

impl<S: tracing::Subscriber> Layer<S> for Interactions {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if event.metadata().target() != "moonframe::interaction" {
            return;
        }
        let mut fields = Fields::new();
        event.record(
            &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                fields.insert(field.name(), format!("{value:?}"));
            },
        );
        if matches!(
            fields.get("stage").map(String::as_str),
            Some("\"enqueue\"" | "\"stale\"")
        ) {
            self.0.send(fields).unwrap();
        }
    }
}

fn repaint(window: &mut Runtime<Ui>) {
    let before = window.stats.commits;
    window.frame(FRAME);
    assert!(window.stats.commits > before);
}

fn idle(window: &mut Runtime<Ui>) {
    assert!(!window.update_if(|ui, tx| poll(ui, 0., tx)));
}

// One text run in each 1x window. During motion, a glyph can be painted
// inside the window and its clip but outside the interpolated label.
fn glyphs(window: &Runtime<Ui>, label: &str) -> (usize, usize) {
    let [x, y, w, h] = rect_of(window, |el| el.text.as_deref() == Some(label));
    let (width, height) = window.viewport;
    let (mut visible, mut inside) = (0, 0);
    for i in &window.instances {
        if !rune::compose::is_glyph(i) || i.fill[3] <= 0. {
            continue;
        }
        let [a, b, glyph_width, glyph_height] = i.rect;
        let [l, t, r, d] = i.clip;
        let (cx, cy) = (a + glyph_width / 2., b + glyph_height / 2.);
        if (l.max(0.)..r.min(width)).contains(&cx) && (t.max(0.)..d.min(height)).contains(&cy) {
            visible += 1;
            if (x..x + w).contains(&cx) && (y..y + h).contains(&cy) {
                inside += 1;
            }
        }
    }
    (visible, inside)
}

fn painted(window: &Runtime<Ui>, label: &str) {
    assert_eq!(glyphs(window, label), (label.len(), label.len()), "{label}");
}

fn input(window: &Runtime<Ui>, owner: &str) -> ProviderInput {
    let ws = window.state.workspace();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.slot(owner).unwrap().drawn_input("files").unwrap()
}

#[test]
fn a_late_main_result_cannot_replace_the_mods_post_restart_click() {
    let app = folder(&source("left", "XX"));
    let side_dir = app.path().join("mods/side");
    fs::create_dir_all(&side_dir).unwrap();
    fs::write(side_dir.join("main.luau"), source("right", "XXXX")).unwrap();
    let files = app.path().join("providers/files");
    fs::create_dir_all(&files).unwrap();
    fs::write(
        files.join("provider.toml"),
        "kind='native'\npublish='latest'",
    )
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    for (dir, name) in [("left", "XXXXXX"), ("right", "XXXXXXXX")] {
        let path = data.path().join(dir);
        fs::create_dir(&path).unwrap();
        fs::write(path.join(name), "").unwrap();
    }
    let path = data.path().to_owned();
    let mut natives = Natives::new();
    natives.insert(
        "files".into(),
        Arc::new(move || moonframe_docs::explorer::at(&path)),
    );
    let mut ui = Ui::open(app.path().to_owned(), None);
    for owner in [SHELL, "side"] {
        assert!(ui.workspace_mut().trace_view(owner, true));
    }
    let (send, events) = mpsc::channel();
    ui.events = Some(events);
    // Route only publications so lifecycle reports cannot cause extra commits.
    let (published, pending) = mpsc::channel();
    ui.providers = Some(Providers::start_with(
        app.path().into(),
        app.path().join("build"),
        Arc::new(move |event| {
            if matches!(event, Event::Newest { .. }) {
                published.send(event).unwrap();
            }
        }),
        natives,
    ));
    let next = || pending.recv_timeout(Duration::from_secs(5)).unwrap();
    let side = Ui::for_window(&ui, "side");
    let runtime = |ui, size| {
        let mut window = Runtime::new(ui, view, size, Env::new(true, 1.));
        window.poll = Some(poll);
        window
    };
    let (mut main, mut side) = (runtime(ui, (800., 600.)), runtime(side, (300., 200.)));
    let (record, records) = mpsc::channel();
    let _trace =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(Interactions(record)));

    send.send(next()).unwrap();
    repaint(&mut main);
    repaint(&mut side);
    let original = input(&main, SHELL);
    assert_eq!(original, input(&side, "side"));
    assert!(original.worker.is_some());
    assert_eq!(original.dispatch, None);
    painted(&main, "XX");
    painted(&side, "XXXX");

    let button = rect_of(&main, |el| el.text.as_deref() == Some("XX"));
    click_at(&mut main, button);
    let held = next();
    let first = records.try_recv().unwrap();
    assert_eq!(first["owner"], SHELL);
    assert_ne!(first["dispatch"], "None");
    repaint(&mut side);
    main.state
        .providers
        .as_mut()
        .unwrap()
        .restart("files")
        .unwrap();
    send.send(next()).unwrap();
    repaint(&mut main);
    repaint(&mut side);
    let restarted = input(&side, "side");
    assert_eq!(restarted.revision, original.revision);
    assert_eq!(restarted.dispatch, None);
    assert!(restarted.worker.is_some());
    assert_ne!(restarted.worker, original.worker);

    let button = rect_of(&side, |el| el.text.as_deref() == Some("XXXX"));
    click_at(&mut side, button);
    assert!(side.state.workspace().has_outgoing());
    repaint(&mut main);
    assert!(!main.state.workspace().has_outgoing());
    let second = records.try_recv().unwrap();
    assert_eq!(second["owner"], "side");
    assert_ne!(first["dispatch"], second["dispatch"]);

    send.send(next()).unwrap();
    repaint(&mut main);
    painted(&side, "XXXX");
    repaint(&mut side);
    let winner = input(&side, "side");
    assert_eq!(winner.worker, restarted.worker);
    assert_eq!(
        (winner.revision.request, winner.revision.generation),
        (2, 2)
    );
    assert!(winner.dispatch.is_some());
    assert_eq!(second["dispatch"], format!("{:?}", winner.dispatch));
    assert_eq!(input(&main, SHELL), winner);
    painted(&main, "XX");
    // Observe each animation step without invalidating either window.
    let mut counts = vec![glyphs(&side, "XXXXXXXX")];
    while side.animating && counts.len() < 60 {
        side.frame(FRAME);
        counts.push(glyphs(&side, "XXXXXXXX"));
    }
    assert!(
        counts.iter().all(|&(visible, _)| visible == 8),
        "{counts:?}"
    );
    assert!(!side.animating);
    painted(&side, "XXXXXXXX");
    eprintln!(
        "Rune mod winner: first frame (visible, inside label) {:?}, all inside by frame {}, settled at {}",
        counts[0],
        counts.iter().position(|&(_, inside)| inside == 8).unwrap() + 1,
        counts.len()
    );
    idle(&mut main);
    idle(&mut side);

    let before = main.state.workspace().views_run();
    send.send(held).unwrap();
    idle(&mut main);
    idle(&mut side);
    assert_eq!(main.state.workspace().views_run(), before);
    let stale = records.try_recv().unwrap();
    assert_eq!(stale["stage"], "\"stale\"");
    assert_eq!(stale["worker"], format!("{:?}", original.worker));
    assert_eq!(stale["dispatch"], first["dispatch"]);
    assert_eq!(stale["request"], winner.revision.request.to_string());
    assert_eq!(stale["generation"], winner.revision.generation.to_string());
    assert_eq!(input(&main, SHELL), winner);
    assert_eq!(input(&side, "side"), winner);
    painted(&main, "XX");
    painted(&side, "XXXXXXXX");
}
