//! Observe the two Inbox owners in the very first GPUI draw after the
//! shared source watcher wakes, then again after the executor settles.
#[path = "../inbox_review.rs"]
mod inbox_review;

use {
    crate::{
        app::{MainWindow, MoonframeApp, main_windows},
        e2e::{Registry, Root, TestAppContext, Window, open_with_root},
        inspect::{Pickable, source_of},
    },
    futures::StreamExt as _,
    gpui_kit::{
        AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement as _, Render,
        Styled as _, canvas, div, point, px, size,
    },
    inbox_review::{Change, FILE, PICKS, Phase, Trial, effects, populate, project},
    moonframe_core::{Data, SHELL},
    moonframe_providers::{Handle, Native, Natives, native::Factory},
    std::{
        cell::RefCell,
        rc::Rc,
        sync::{Arc, mpsc},
        time::{Duration, Instant},
    },
};

const WAIT: Duration = Duration::from_secs(5);

// Workspace::take_outbox is drained by GPUI during dispatch and reload.
// Observe the actual native delivery, including any accidental repeats.
type Delivery = (String, String, Data);
struct Requests(mpsc::Sender<Delivery>);

impl Native for Requests {
    fn start(&mut self, _: &Handle) -> Result<(), String> {
        Ok(())
    }

    fn tick(&mut self, _: &Handle) {}

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        self.0
            .send((host.name().into(), from.into(), message))
            .unwrap();
    }
}

fn providers() -> (Natives, mpsc::Receiver<Delivery>) {
    let (tx, rx) = mpsc::channel();
    let factory: Factory = Arc::new(move || Box::new(Requests(tx.clone())));
    (
        PICKS
            .map(|(owner, _)| (owner.into(), factory.clone()))
            .into(),
        rx,
    )
}

#[derive(Default)]
struct Paints {
    phase: Option<Phase>,
    frames: Vec<(Instant, Frame)>,
}

struct Observed(Entity<MainWindow>, Rc<RefCell<Paints>>);

impl Render for Observed {
    fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
        let paints = self.1.clone();
        div().size_full().child(self.0.clone()).child(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    let mut paints = paints.borrow_mut();
                    if let Some(phase) = paints.phase {
                        let [app] = &main_windows(cx)[..] else {
                            panic!("one Inbox window")
                        };
                        let app = app.read(cx);
                        let frame = Frame::read(app, window);
                        phase.check(&app.workspace);
                        paints.frames.push((Instant::now(), frame));
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

struct Frame {
    number: u64,
    labels: [Vec<String>; 2],
    widths: Vec<f32>,
}

impl Frame {
    fn read(app: &MoonframeApp, win: &gpui_kit::Window) -> Self {
        let viewport = Bounds::new(Default::default(), win.viewport_size());
        let sink = app.inspector.recorded();
        let placed = sink.borrow();
        let mut widths = Vec::new();
        let labels = PICKS.map(|(owner, _)| {
            let class = format!("column.{owner}");
            let pane = placed
                .iter()
                .find(|p| p.crumb.label == class)
                .unwrap()
                .bounds;
            let mut labels = Vec::new();
            for p in placed.iter() {
                let Some(Pickable::Text(text)) = &p.crumb.block else {
                    continue;
                };
                if !(text.starts_with("Draft: ")
                    || text == "Unsent draft"
                    || text == "You: On my way"
                    || text == "Bring lunch")
                    || source_of(p, &app.workspace).0 != owner
                {
                    continue;
                }
                assert_eq!(p.visible.intersect(&viewport).intersect(&pane), p.bounds);
                assert!(p.bounds.size.width > px(0.) && p.bounds.size.height > px(0.));
                labels.push(text.to_string());
                widths.push(f32::from(p.bounds.size.width));
            }
            labels
        });
        Self {
            number: app.inspector.frame(),
            labels,
            widths,
        }
    }

    fn check(&self, trial: &Trial, phase: Phase, stage: &str) {
        eprintln!(
            "inbox_native,GPUI,{},{phase:?},{stage},{},{:?},{:?}",
            trial.arm, self.number, self.labels, self.widths
        );
        assert_eq!(self.labels, phase.labels());
    }
}

fn settled(w: &mut Window<'_>, trial: &Trial, phase: Phase) {
    w.settle();
    w.cx.update(|win, cx| {
        let app = w.app.read(cx);
        phase.check(&app.workspace);
        Frame::read(app, win).check(trial, phase, "settled");
    });
}

fn publish(w: &mut Window<'_>, trial: &Trial, change: Change, paints: &RefCell<Paints>) {
    let root = w._folder.path();
    let path = root.join(FILE);
    let (events, mut reports) = w.app.update(w.cx, |app, cx| {
        app.watch_source_reload(path.clone(), cx).unwrap()
    });
    paints.borrow_mut().phase = Some(change.result());
    let start = Instant::now();
    w.cx.read_entity(&w.app, |app, _| trial.publish(root, &app.workspace, change));
    let receipt = Instant::now();
    let deadline = receipt + WAIT;
    while events
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap()
        != path
    {}
    let foreground = w.cx.foreground_executor().clone();
    let (event, begin, end, before, outcome) = foreground.block_test(reports.next()).unwrap();
    w.cx.run_until_parked();
    let frames = paints.take().frames;
    let (observed, first) = frames
        .iter()
        .find(|(_, f)| f.number > before)
        .expect("first watcher paint");
    assert_eq!(first.number, before + 1);
    assert!(
        start <= event && event <= begin && receipt <= begin && begin <= end && end <= *observed
    );
    first.check(trial, change.result(), "first");
    settled(w, trial, change.result());
    let us = |t: Instant| (t - start).as_micros();
    eprintln!(
        "inbox_native_us,GPUI,{},{change:?},{},{},{},{},{},{},{outcome:?},before={before}",
        trial.arm,
        us(receipt),
        us(event),
        us(begin),
        us(*observed),
        us(Instant::now()),
        us(end)
    );
}

fn run(cx: &mut TestAppContext, trial: Trial) {
    cx.executor().allow_parking();
    let dir = project(&trial.starter);
    let mut ws = crate::capabilities::open_for_window(dir.path(), false, None);
    populate(&mut ws);
    let paints = Rc::new(RefCell::new(Paints::default()));
    let (natives, requests) = providers();
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        natives,
        |main, window, cx| {
            let observed = cx.new(|_| Observed(main, paints.clone()));
            Root::new(observed, window, cx)
        },
    );
    w.cx.simulate_resize(size(px(800.), px(600.)));
    w.settle();
    for ((owner, id), expected) in PICKS.into_iter().zip(effects()) {
        let pane = w.bounds(owner);
        let y = if id == "a" {
            32.
        } else {
            96.
        };
        w.click_at(point(pane.center().x, pane.top() + px(y)));
        assert_eq!(requests.recv_timeout(WAIT).unwrap(), expected);
    }
    w.cx.dispatch_action(crate::actions::Inspect);
    w.app.update(w.cx, |app, cx| {
        trial.reject_stale(w._folder.path(), &mut app.workspace, Change::Apply);
        cx.notify();
    });
    settled(&mut w, &trial, Phase::Initial);
    publish(&mut w, &trial, Change::Apply, &paints);
    w.app.update(w.cx, |app, cx| {
        trial.reject_stale(w._folder.path(), &mut app.workspace, Change::Undo);
        cx.notify();
    });
    settled(&mut w, &trial, Phase::Newer);
    publish(&mut w, &trial, Change::Undo, &paints);
    w.app
        .update(w.cx, |app, cx| app.deliver(SHELL, Data::from("end"), cx));
    let mut received = [
        requests.recv_timeout(WAIT).unwrap(),
        requests.recv_timeout(WAIT).unwrap(),
    ];
    received.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        received,
        PICKS.map(|(owner, _)| (owner.into(), SHELL.into(), Data::from("end")))
    );
}

#[gpui_kit::test]
fn ordinary(cx: &mut TestAppContext) {
    run(cx, Trial::ordinary());
}

#[gpui_kit::test]
fn declarative(cx: &mut TestAppContext) {
    run(cx, Trial::declarative());
}

#[test]
fn submissions_match_the_archive() {
    use {
        sha2::{Digest as _, Sha256},
        std::fmt::Write as _,
    };
    let archive: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../scripts/explorer/raw/authoring/inbox-attempts-v1.json"
    ))
    .unwrap();
    for trial in [Trial::ordinary(), Trial::declarative()] {
        for (key, source) in [
            ("starter_sha256", trial.starter),
            ("candidate_sha256", trial.candidate),
        ] {
            let mut hash = String::new();
            for byte in Sha256::digest(source.as_bytes()) {
                write!(hash, "{byte:02x}").unwrap();
            }
            assert_eq!(archive[trial.arm][key], hash, "{} {key}", trial.arm);
        }
    }
}
