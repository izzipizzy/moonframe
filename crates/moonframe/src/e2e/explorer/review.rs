//! A reviewed module replacement through the GPUI file watcher. Read the
//! native inspector's current prepaint record before dispatching another frame.

#[path = "../files_review.rs"]
mod files_review;

use {
    crate::{
        app::{MainWindow, MoonframeApp, main_windows},
        e2e::{
            Natives, Registry, Root, TestAppContext, Window,
            explorer::{FILES, HOST, files, labels},
            folder, open_with_root,
        },
        inspect::{Pickable, source_of},
    },
    files_review::Trial,
    futures::StreamExt as _,
    gpui_kit::{
        AppContext as _, Bounds, Context, Entity, FocusHandle, IntoElement, ParentElement as _,
        Pixels, Render, Styled as _, canvas, div, point, px,
    },
    moonframe_core::{Data, SHELL, Workspace},
    std::{
        cell::RefCell,
        fs,
        rc::Rc,
        time::{Duration, Instant},
    },
};

// The executor can draw twice in one drain. Sample the inspector during
// each paint so a later draw can never stand in for the first one.
#[derive(Default)]
struct Paints {
    focus: Option<FocusHandle>,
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
                    if let Some(focus) = &paints.focus {
                        let [app] = &main_windows(cx)[..] else {
                            panic!("one Files window")
                        };
                        let frame = Frame::read(app.read(cx), window, focus);
                        paints.frames.push((Instant::now(), frame));
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

#[derive(Debug)]
struct Frame {
    number: u64,
    width: Pixels,
    name: Bounds<Pixels>,
    size: Option<Bounds<Pixels>>,
    cursor: Option<i64>,
}

impl Frame {
    fn read(app: &MoonframeApp, win: &gpui_kit::Window, focus: &FocusHandle) -> Self {
        assert!(focus.is_focused(win), "filter lost keyboard focus");
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let state = ws.slot(FILES).unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("selected"), Some(&Data::from("src/main.rs")));
        assert_eq!(state.get("selectedRoot"), Some(&Data::from("/sample")));
        let sink = app.inspector.recorded();
        let placed = sink.borrow();
        let pane = placed
            .iter()
            .find(|p| p.crumb.label == "column.pane")
            .expect("framed Files pane")
            .bounds;
        let viewport = Bounds::new(Default::default(), win.viewport_size());
        let text = |value: &str| {
            let mut matches = placed.iter().filter(|p| {
                matches!(&p.crumb.block, Some(Pickable::Text(t)) if t == value)
                    && source_of(p, ws).0 == FILES
            });
            let node = matches.next()?;
            assert!(matches.next().is_none(), "duplicate {value}");
            assert_eq!(
                node.visible.intersect(&viewport).intersect(&pane),
                node.bounds,
                "{value}"
            );
            assert!(node.bounds.size.width > px(0.) && node.bounds.size.height > px(0.));
            Some(node)
        };
        let main = text("main.rs").expect("main.rs in the framed mount");
        let size = text("12 KB");
        assert_eq!(text("0 B").is_some(), size.is_some());
        if let Some(size) = size {
            assert!(
                main.bounds.top() < size.bounds.bottom()
                    && size.bounds.top() < main.bounds.bottom()
            );
        }
        Self {
            number: app.inspector.frame(),
            width: pane.size.width,
            name: main.bounds,
            size: size.map(|node| node.bounds),
            cursor: state.get("cursor").and_then(Data::as_i64),
        }
    }

    fn current(w: &mut Window<'_>, focus: &FocusHandle) -> Self {
        w.cx.update(|win, cx| Self::read(w.app.read(cx), win, focus))
    }

    fn record(&self, phase: &str) {
        // Inspector frame, pane width, cursor (0 = none), name y, size
        // present, size x/y/width/height. Coordinates are logical points.
        let rect = self.size.unwrap_or_default();
        eprintln!(
            "files_gpui_frame,{phase},{},{},{},{},{},{},{},{},{}",
            self.number,
            f32::from(self.width),
            self.cursor.unwrap_or(0),
            f32::from(self.name.top()),
            self.size.is_some(),
            f32::from(rect.left()),
            f32::from(rect.top()),
            f32::from(rect.size.width),
            f32::from(rect.size.height)
        );
    }

    fn check(&self, width: i64, sizes: bool, anchor: &Self) {
        assert_eq!(self.width, px(width as f32));
        assert_eq!(self.size.is_some(), sizes, "{self:?}");
        assert_eq!(self.name.top(), anchor.name.top(), "scroll moved: {self:?}");
        assert_eq!(self.cursor, anchor.cursor);
    }
}

fn settled(w: &mut Window<'_>, focus: &FocusHandle, width: i64, sizes: bool, anchor: &Frame) {
    w.settle();
    let frame = Frame::current(w, focus);
    frame.record("settled");
    frame.check(width, sizes, anchor);
    w.cx.read_entity(&w.app, |app, _| {
        let ws = &app.workspace;
        assert!(labels(ws, "explorer").is_empty());
        let actual = labels(ws, FILES);
        if sizes {
            assert_eq!(actual, ["12 KB", "0 B"]);
        } else {
            assert!(actual.is_empty(), "{actual:?}");
        }
    });
}

fn resize(w: &mut Window<'_>, focus: &FocusHandle, width: i64, anchor: &Frame) {
    let first = w.cx.update(|win, cx| {
        w.app.update(cx, |app, cx| {
            app.workspace.send(SHELL, SHELL, Data::Integer(width));
            cx.notify();
        });
        win.refresh();
        win.draw(cx).clear(cx);
        Frame::read(w.app.read(cx), win, focus)
    });
    first.record("resize-first");
    assert_eq!(first.width, px(width as f32));
    assert_eq!(first.name.top(), anchor.name.top());
    settled(w, focus, width, width >= 240, anchor);
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    starter: &str,
    paints: Rc<RefCell<Paints>>,
) -> (Window<'a>, FocusHandle, Frame) {
    cx.executor().allow_parking();
    // Full reload runs the shell's init again. Keep its startup width
    // equal to the width where this trial publishes and undoes.
    let stage = folder(&HOST.replace("return 241", "return 239"));
    let module = stage.path().join("mods/explorer");
    fs::create_dir_all(&module).unwrap();
    fs::write(module.join("main.luau"), starter).unwrap();
    // Keep initial file creation events out of the watched tree.
    let dir = tempfile::tempdir().unwrap();
    fs::rename(stage.path(), dir.path()).unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("files", files());
    ws.send(FILES, FILES, Data::map([("toggle", Data::from("src"))]));
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            let observed = cx.new(|_| Observed(main, paints));
            Root::new(observed, window, cx)
        },
    );
    w.settle();
    let pane = w.bounds("pane");
    w.click_at(point(pane.center().x, pane.top() + px(44.)));
    let focus = w.cx.update(|win, cx| win.focused(cx).unwrap());
    w.keys("down down enter");
    w.cx.dispatch_action(crate::actions::Inspect);
    w.settle();
    let initial = Frame::current(&mut w, &focus);
    initial.record("unscrolled");
    initial.check(239, true, &initial);
    w.click_at(initial.name.center());
    w.wheel("pane", 12.);
    let baseline = Frame::current(&mut w, &focus);
    baseline.record("baseline");
    assert_eq!(initial.name.top() - baseline.name.top(), px(12.));
    assert_eq!(baseline.cursor, None);
    baseline.check(239, true, &baseline);
    (w, focus, baseline)
}

fn publish(
    w: &mut Window<'_>,
    focus: &FocusHandle,
    trial: &Trial,
    undo: bool,
    anchor: &Frame,
    paints: &RefCell<Paints>,
) {
    let root = w._folder.path();
    let path = root.join("mods/explorer/main.luau");
    let (events, mut reports) = w.app.update(w.cx, |app, cx| {
        app.watch_edit(path.clone(), trial.single_mod, cx).unwrap()
    });
    paints.borrow_mut().focus = Some(focus.clone());
    let draws =
        w.cx.read_entity(&w.app, |app, _| files_review::Draws::read(&app.workspace));
    let start = Instant::now();
    w.cx.read_entity(&w.app, |app, _| {
        if undo {
            trial.undo(root, &app.workspace);
        } else {
            trial.apply(root, &app.workspace);
        }
    });
    let receipt = Instant::now();
    let deadline = receipt + Duration::from_secs(5);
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
    let phase = if undo {
        "undo"
    } else {
        "apply"
    };
    let us = |at: Instant| (at - start).as_micros();
    eprintln!(
        "files_gpui_us,{phase},{outcome:?},{},{},{},{},{},before={before}",
        us(receipt),
        us(event),
        us(begin),
        us(end),
        us(*observed)
    );
    assert_eq!(
        outcome,
        if trial.single_mod {
            moonframe_core::ShellReload::Applied
        } else {
            moonframe_core::ShellReload::Full
        }
    );
    w.cx.read_entity(&w.app, |app, _| {
        draws.check(&app.workspace, trial.single_mod)
    });
    first.record(phase);
    assert!(start <= event && event <= begin && receipt <= begin);
    assert!(begin <= end && end <= *observed);
    assert_eq!(first.number, before + 1);
    first.check(239, undo, anchor);
    settled(w, focus, 239, undo, anchor);
}

fn run(cx: &mut TestAppContext, trial: Trial) {
    let paints = Rc::new(RefCell::new(Paints::default()));
    let (mut w, focus, baseline) = open(cx, trial.starter(), paints.clone());
    publish(&mut w, &focus, &trial, false, &baseline, &paints);
    for width in [240, 241, 239] {
        resize(&mut w, &focus, width, &baseline);
    }
    // A new keyboard cursor highlights the same file. Undo has to keep
    // this later input as well as the selection and the original focus.
    w.keys("down down");
    let revealed = Frame::current(&mut w, &focus);
    w.wheel("pane", 16.);
    let newer = Frame::current(&mut w, &focus);
    newer.record("newer");
    assert_eq!(newer.cursor, Some(2));
    assert_eq!(revealed.name.top() - newer.name.top(), px(16.));
    publish(&mut w, &focus, &trial, true, &newer, &paints);
    w.keys("down");
    let navigated = Frame::current(&mut w, &focus);
    navigated.record("down");
    assert_eq!(navigated.cursor, Some(3));
}

#[gpui_kit::test]
fn ordinary(cx: &mut TestAppContext) {
    eprintln!("files_gpui_arm,ordinary");
    run(cx, Trial::ordinary());
}

#[gpui_kit::test]
fn declarative(cx: &mut TestAppContext) {
    eprintln!("files_gpui_arm,declarative");
    run(cx, Trial::declarative());
}

#[test]
fn submissions_match_the_archive() {
    use {
        sha2::{Digest as _, Sha256},
        std::fmt::Write as _,
    };
    let archive: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../scripts/explorer/raw/authoring/files-attempts-v1.json"
    ))
    .unwrap();
    for (arm, trial) in [
        ("ordinary", Trial::ordinary()),
        ("declarative", Trial::declarative()),
    ] {
        for (key, source) in [
            ("starter_sha256", trial.starter()),
            ("submission_sha256", trial.candidate()),
        ] {
            let mut hash = String::new();
            for byte in Sha256::digest(source.as_bytes()) {
                write!(hash, "{byte:02x}").unwrap();
            }
            assert_eq!(archive["attempts"][arm][key], hash, "{arm} {key}");
        }
    }
}

#[gpui_kit::test]
fn module_watcher(cx: &mut TestAppContext) {
    eprintln!("files_gpui_arm,incremental");
    run(cx, Trial::ordinary().incremental());
}
