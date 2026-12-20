//! Apply and freshly undo each submitted palette edit via the real GPUI
//! watcher, keeping the same window and native field throughout.
use crate::e2e::command_palette::driver;

use {
    crate::{
        app::{MainWindow, MoonframeApp, main_windows},
        e2e::{Natives, Registry, Root, TestAppContext, Window, open_with_root},
        inspect::{Pickable, source_of},
    },
    driver::{Change, Trial, flip, project, publish},
    futures::StreamExt as _,
    gpui_kit::{
        App, AppContext as _, Bounds, Context, Entity, FocusHandle, IntoElement, KeyDownEvent,
        Keystroke, ParentElement as _, Render, Styled as _, canvas, div, px, size,
    },
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, Data, SHELL, SemanticAction, ShellReload,
        ViewWork, Workspace,
    },
    std::{
        cell::RefCell,
        rc::Rc,
        time::{Duration, Instant},
    },
};

const OWNER: &str = "shell/command-palette#demo";
const OPERATE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn target(id: &str) -> SemanticAction {
    SemanticAction {
        action: "demo.choose".into(),
        id: id.into(),
    }
}

fn state(ws: &Workspace, owner: &str) -> Data {
    ws.slot(owner).unwrap().state().unwrap().unwrap()
}

pub(super) fn receipts(ws: &Workspace, count: i64, last: &str) {
    let parent = state(ws, SHELL);
    assert_eq!(parent.get("count").and_then(Data::as_i64), Some(count));
    assert_eq!(parent.get("last").and_then(Data::as_str), Some(last));
}

// The executor can draw several frames in a single drain. Sample at paint
// time so the settled record cannot stand in for the first watcher draw.
#[derive(Default)]
pub(super) struct Paints {
    pub(super) focus: Option<FocusHandle>,
    pub(super) frames: Vec<(Instant, Frame)>,
}

pub(super) struct Observed(
    pub(super) Entity<MainWindow>,
    pub(super) Rc<RefCell<Paints>>,
);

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
                            panic!("expected one palette window")
                        };
                        let observed = Instant::now();
                        let frame = Frame::read(app.read(cx), window, cx, focus);
                        paints.frames.push((observed, frame));
                    }
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

#[derive(Debug)]
pub(super) struct Frame {
    pub(super) number: u64,
    detail: String,
    width: f32,
    query: String,
    cursor: String,
    index: i64,
    flipped: bool,
}

impl Frame {
    fn read(app: &MoonframeApp, win: &gpui_kit::Window, cx: &App, focus: &FocusHandle) -> Self {
        assert!(focus.is_focused(win), "query lost focus");
        let (wiring, query) = app.inputs.focused(win, cx).expect("focused native field");
        assert_eq!(wiring.owner, OWNER);
        assert!(wiring.to.is_none() && !wiring.disabled);
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        receipts(ws, 0, "");
        assert_eq!(app.inputs.text(OWNER, "query", cx).as_ref(), Some(&query));
        let child = state(ws, OWNER);
        assert_eq!(
            child.get("query").and_then(Data::as_str),
            Some(query.as_str())
        );
        assert_eq!(child.get("cursor_action"), Some(&Data::from("demo.choose")));
        let cursor = child
            .get("cursor")
            .and_then(Data::as_str)
            .unwrap()
            .to_owned();
        // Disabled B never has selected styling. Read the actual GPUI
        // Return binding independently of the stored numerical index.
        assert_eq!(
            wiring.submit,
            Some(Data::map([
                ("msg", "run".into()),
                ("id", cursor.as_str().into()),
                ("action", "demo.choose".into()),
            ]))
        );
        let index = child.get("highlighted").and_then(Data::as_i64).unwrap();
        let sink = app.inspector.recorded();
        let placed = sink.borrow();
        let viewport = Bounds::new(Default::default(), win.viewport_size());
        let label = |value: &str| {
            let mut nodes = placed.iter().filter(|p| {
                matches!(&p.crumb.block, Some(Pickable::Text(t)) if t == value)
                    && source_of(p, ws).0 == OWNER
            });
            let node = nodes.next().unwrap_or_else(|| panic!("missing {value}"));
            assert!(nodes.next().is_none(), "duplicate {value}");
            node
        };
        let b = label("Run B");
        let flipped = b.bounds.top() < label("Run A").bounds.top();
        let row = b
            .crumb
            .trail()
            .into_iter()
            .find(|c| c.label.starts_with("row.command-palette-row"))
            .unwrap();
        let mut details = placed.iter().filter_map(|p| {
            let Some(Pickable::Text(text)) = &p.crumb.block else {
                return None;
            };
            (text != "Run B" && p.crumb.trail().iter().any(|c| Rc::ptr_eq(c, &row)))
                .then_some((p, text))
        });
        let (node, detail) = details.next().expect("B detail in the same row");
        assert!(details.next().is_none());
        assert_eq!(node.visible.intersect(&viewport), node.bounds);
        assert!(node.bounds.size.width > px(0.) && node.bounds.size.height > px(0.));
        Self {
            number: app.inspector.frame(),
            detail: detail.clone(),
            width: f32::from(node.bounds.size.width),
            query,
            cursor,
            index,
            flipped,
        }
    }

    pub(super) fn check(&self, arm: &str, stage: &str, expected: Expected) {
        eprintln!("palette_gpui,{arm},{stage},{self:?},focus=same,receipts=0");
        assert_eq!(self.detail, expected.detail);
        assert_eq!(self.query, expected.query);
        assert_eq!(self.index, expected.index);
        assert_eq!(self.cursor, expected.cursor);
        assert_eq!(self.flipped, expected.flipped);
        assert!(self.width > 0.);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Expected {
    pub(super) detail: &'static str,
    pub(super) query: &'static str,
    pub(super) index: i64,
    pub(super) cursor: &'static str,
    pub(super) flipped: bool,
}

pub(super) const START: Expected = Expected {
    detail: "Save first",
    query: "run",
    index: 2,
    cursor: "b",
    flipped: false,
};
const APPLIED: Expected = Expected {
    detail: "Local · Unavailable: Save first",
    ..START
};
pub(super) const FLIPPED: Expected = Expected {
    detail: "Local · Unavailable: Needs sync",
    flipped: true,
    ..START
};
const EDITED: Expected = Expected {
    query: "ru",
    index: 1,
    ..FLIPPED
};
pub(super) const UNDONE: Expected = Expected {
    detail: "Needs sync",
    ..EDITED
};

pub(super) fn settled(
    w: &mut Window<'_>,
    focus: &FocusHandle,
    arm: &str,
    stage: &str,
    expected: Expected,
) -> String {
    w.settle();
    w.cx.update(|win, cx| {
        let app = w.app.read(cx);
        Frame::read(app, win, cx, focus).check(arm, stage, expected);
        let ws = &app.workspace;
        let catalog = ws.view_actions(OWNER, OPERATE).unwrap();
        assert!(ws.view_actions(SHELL, OPERATE).unwrap().actions.is_empty());
        let ids = if expected.flipped {
            ["b", "a"]
        } else {
            ["a", "b"]
        };
        assert!(
            catalog
                .actions
                .iter()
                .map(|a| &a.target)
                .eq(ids.map(target).iter())
        );
        for item in &catalog.actions {
            assert!(!item.ambiguous);
            assert_eq!(item.disabled, item.target.id == "b");
            assert_eq!(item.supported, !item.disabled);
            assert_eq!(
                item.selected,
                !item.disabled && item.target.id == expected.cursor
            );
        }
        assert_eq!(
            ws.checked_action_reference(OWNER, OPERATE, &target("b"), &catalog.revision),
            Err(ActionError::Disabled)
        );
        catalog.revision
    })
}

fn review(
    w: &mut Window<'_>,
    focus: &FocusHandle,
    trial: &Trial,
    change: Change,
    paints: &RefCell<Paints>,
    previous: &str,
) {
    let (stage, expected, source) = match change {
        Change::Apply => ("apply", APPLIED, &trial.candidate),
        Change::Undo => ("undo", UNDONE, &trial.starter),
    };
    let root = w._folder.path();
    let path = root.join("components/command-palette.luau");
    let (events, mut reports) = w.app.update(w.cx, |app, cx| {
        app.watch_source_reload(path.clone(), cx).unwrap()
    });
    paints.borrow_mut().focus = Some(focus.clone());
    let start = Instant::now();
    w.cx.read_entity(&w.app, |app, _| {
        publish(root, &app.workspace, trial, change)
    });
    let receipt = Instant::now();
    assert_eq!(&std::fs::read_to_string(&path).unwrap(), source);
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
        .expect("watcher draw");
    assert_eq!(outcome, ShellReload::Full);
    assert_eq!(first.number, before + 1);
    assert!(
        start <= event && event <= begin && receipt <= begin && begin <= end && end <= *observed
    );
    first.check(trial.arm, &format!("{stage}-first"), expected);
    let current = settled(w, focus, trial.arm, &format!("{stage}-settled"), expected);
    let done = Instant::now();
    assert_ne!(current, previous);
    w.cx.read_entity(&w.app, |app, _| {
        assert_eq!(
            app.workspace
                .checked_action_reference(OWNER, OPERATE, &target("a"), previous),
            Err(ActionError::Stale)
        );
    });
    let us = |at: Instant| (at - start).as_micros();
    eprintln!(
        "palette_gpui_us,{},{stage},{outcome:?},before={before},publish={},event={},begin={},end={},paint={},settled={}",
        trial.arm,
        us(receipt),
        us(event),
        us(begin),
        us(end),
        us(*observed),
        us(done),
    );
}

// Picking consumes Down and Return. Stop picking while sending keys so
// a zero receipt actually tests the field and its availability guard.
pub(super) fn key(w: &mut Window<'_>, arm: &str, key: &'static str, deliveries: usize) {
    w.cx.dispatch_action(crate::actions::Inspect);
    w.settle();
    w.app.update(w.cx, |app, _| {
        assert!(!app.inspector.picking);
        for owner in [OWNER, SHELL] {
            assert!(app.workspace.trace_view(owner, true));
        }
    });
    // simulate_keystrokes adds a simulated IME newline on propagation.
    // Send just the native key event to the single-line editor instead.
    w.cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    w.settle();
    w.app.update(w.cx, |app, _| {
        let ws = &mut app.workspace;
        for (owner, expected) in [(OWNER, 1), (SHELL, deliveries)] {
            let updates = ws
                .slot(owner)
                .unwrap()
                .view_history()
                .filter(|sample| {
                    assert!(sample.succeeded);
                    sample.work == ViewWork::Update
                })
                .count();
            eprintln!("palette_gpui_key,{arm},{key},{owner},updates={updates}");
            assert_eq!(updates, expected, "{owner} on {key}");
            assert!(ws.trace_view(owner, false));
        }
    });
    w.cx.dispatch_action(crate::actions::Inspect);
}

fn run(cx: &mut TestAppContext, trial: Trial) {
    cx.executor().allow_parking();
    let dir = project(&trial.starter);
    let ws = crate::capabilities::open_for_window(dir.path(), false, None);
    let paints = Rc::new(RefCell::new(Paints::default()));
    let mut w = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            let observed = cx.new(|_| Observed(main, paints.clone()));
            Root::new(observed, window, cx)
        },
    );
    w.cx.simulate_resize(size(px(900.), px(700.)));
    w.settle();
    let focus =
        w.cx.update(|win, cx| win.focused(cx).expect("query autofocus"));
    w.typed("run");
    w.keys("down");
    w.cx.dispatch_action(crate::actions::Inspect);
    settled(&mut w, &focus, trial.arm, "initial", START);
    key(&mut w, trial.arm, "enter", 0);
    let initial = settled(&mut w, &focus, trial.arm, "disabled-return", START);
    review(&mut w, &focus, &trial, Change::Apply, &paints, &initial);
    key(&mut w, trial.arm, "enter", 0);
    settled(&mut w, &focus, trial.arm, "apply-disabled-return", APPLIED);

    w.app.update(w.cx, |app, cx| {
        flip(&mut app.workspace);
        cx.notify();
    });
    settled(&mut w, &focus, trial.arm, "reordered", FLIPPED);
    key(&mut w, trial.arm, "backspace", 0);
    let newer = settled(&mut w, &focus, trial.arm, "edited", EDITED);
    review(&mut w, &focus, &trial, Change::Undo, &paints, &newer);
    key(&mut w, trial.arm, "enter", 0);
    settled(&mut w, &focus, trial.arm, "undo-disabled-return", UNDONE);
    key(&mut w, trial.arm, "down", 0);
    settled(&mut w, &focus, trial.arm, "enabled", Expected {
        index: 2,
        cursor: "a",
        ..UNDONE
    });
    key(&mut w, trial.arm, "enter", 1);
    w.settle();
    w.cx.update(|win, cx| {
        let app = w.app.read(cx);
        assert!(focus.is_focused(win));
        assert_eq!(app.inputs.text(OWNER, "query", cx).as_deref(), Some(""));
        let ws = &app.workspace;
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        receipts(ws, 1, "a");
        assert_eq!(state(ws, OWNER).get("query"), Some(&Data::from("")));
        eprintln!(
            "palette_gpui,{},enabled-return,frame={},receipts=1,last=a,query=empty,focus=same",
            trial.arm,
            app.inspector.frame()
        );
    });
}

#[gpui_kit::test]
fn ordinary(cx: &mut TestAppContext) {
    run(cx, Trial::ordinary());
}

#[gpui_kit::test]
fn declarative(cx: &mut TestAppContext) {
    run(cx, Trial::declarative());
}
