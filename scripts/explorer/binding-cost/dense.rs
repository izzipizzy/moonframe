//! A measured rebuild spans request_layout, prepaint, paint and arena clearing.
use gpui::{
    App, Context, Empty, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton,
    MouseDownEvent, MouseUpEvent, PlatformInput, TestAppContext, Window, div, point, prelude::*,
    px, rgb, size,
};
use std::{cell::Cell, env, rc::Rc, time::Instant};

const ROWS: usize = 32;
const COLS: usize = 16;
const CELLS: usize = ROWS * COLS;
const WIDTH: f32 = 56.;
const HEIGHT: f32 = 22.;
const TARGET: usize = 16 * COLS + 8;

#[derive(Default)]
struct Counts {
    draws: Cell<usize>,
    built: Cell<usize>,
    prepainted: Cell<usize>,
    clicks: Cell<usize>,
    last: Cell<Option<(usize, usize)>>,
    checksum: Cell<u64>,
}

struct List {
    focus: FocusHandle,
    counts: Rc<Counts>,
    epoch: usize,
    gap: bool,
}

impl Render for List {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut list = div().flex().flex_col().size_full();
        let mut checksum = 0u64;
        let mut built = 0;
        self.counts.draws.update(|n| n + 1);
        for row in 0..ROWS {
            let counts = self.counts.clone();
            let mut line =
                div()
                    .flex()
                    .h(px(HEIGHT))
                    .on_children_prepainted(move |children, _, _| {
                        counts.prepainted.update(|n| n + children.len());
                    });
            for col in 0..COLS {
                let id = row * COLS + col;
                let epoch = self.epoch;
                let value = ((id * 127 + epoch * 29) & 255) as u32;
                checksum = checksum.wrapping_mul(31).wrapping_add(value.into());
                built += 1;
                let mut cell = div()
                    .id(id)
                    .w(px(WIDTH))
                    .h(px(HEIGHT))
                    .bg(rgb(0x123400 + value));
                if id == TARGET {
                    cell = cell.track_focus(&self.focus);
                }
                if id != TARGET || !self.gap {
                    let counts = self.counts.clone();
                    cell = cell.on_click(move |_, _, _| {
                        counts.clicks.update(|n| n + 1);
                        counts.last.set(Some((id, epoch)));
                    });
                }
                if col % 4 == 0 {
                    cell = cell
                        .on_aux_click(|_, _, _| panic!("unexpected auxiliary activation"))
                        .on_drag(id, |_, _, _, cx| cx.new(|_| Empty));
                }
                line = line.child(cell);
            }
            list = list.child(line);
        }
        self.counts.built.update(|n| n + built);
        self.counts.checksum.set(checksum);
        list
    }
}

fn inputs(mode: &str) -> Option<(PlatformInput, PlatformInput)> {
    let position = point(
        px((TARGET % COLS) as f32 * WIDTH + WIDTH / 2.),
        px((TARGET / COLS) as f32 * HEIGHT + HEIGHT / 2.),
    );
    let button = MouseButton::Left;
    match mode {
        "ordinary" => None,
        "pointer" => Some((
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                button,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                position,
                button,
                modifiers: Default::default(),
                click_count: 1,
            }),
        )),
        "space" => {
            let keystroke = Keystroke::parse("space").unwrap();
            Some((
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: keystroke.clone(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                PlatformInput::KeyUp(KeyUpEvent { keystroke }),
            ))
        },
        _ => unreachable!(),
    }
}

fn timed(measure: bool, f: impl FnOnce()) -> u128 {
    let start = measure.then(Instant::now);
    f();
    start.map_or(0, |t| t.elapsed().as_nanos())
}

#[gpui::test]
fn dense(cx: &mut TestAppContext) {
    let arm = env::var("BIND_ARM").unwrap();
    let measure = env::var("BIND_MEASURE").as_deref() == Ok("1");
    let warm: usize = env::var("BIND_WARM").unwrap().parse().unwrap();
    let rounds: usize = env::var("BIND_ROUNDS").unwrap().parse().unwrap();
    let offset: usize = env::var("BIND_OFFSET").unwrap().parse().unwrap();
    let counts = Rc::new(Counts::default());
    let (view, cx) = cx.add_window_view(|w, cx| {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        List {
            focus,
            counts: counts.clone(),
            epoch: 0,
            gap: false,
        }
    });
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.run_until_parked();
    let redraw = |w: &mut Window, cx: &mut App, epoch, gap| {
        view.update(cx, |s, _| {
            s.epoch = epoch;
            s.gap = gap;
        });
        w.refresh();
        w.draw(cx).clear(cx);
    };
    cx.update(|w, cx| {
        assert!(w.viewport_size().width >= px(WIDTH * COLS as f32));
        assert!(w.viewport_size().height >= px(HEIGHT * ROWS as f32));
        redraw(w, cx, 0, false);
    });
    cx.run_until_parked();
    let idle = |cx: &mut gpui::VisualTestContext| {
        let before = counts.draws.get();
        for _ in 0..16 {
            cx.run_until_parked();
        }
        assert_eq!(before, counts.draws.get());
        println!("IDLE 16 {}", counts.draws.get() - before);
    };
    idle(cx);
    let mut output = Vec::with_capacity(3 * (warm + rounds));
    let modes = ["ordinary", "pointer", "space"];
    cx.update(|w, cx| {
        for k in 0..3 {
            let mode = modes[(offset
                + if offset < 3 {
                    k
                } else {
                    2 - k
                })
                % 3];
            // Switching to keyboard can synchronously draw a dirty window.
            // Prime each mode outside timing and account for that work independently.
            let before = counts.draws.get();
            let receipts = counts.clicks.get();
            if let Some((down, up)) = inputs(mode) {
                w.dispatch_event(down, cx);
                w.dispatch_event(up, cx);
            }
            redraw(w, cx, 0, false);
            println!(
                "PRIME {mode} {} {}",
                counts.draws.get() - before,
                counts.clicks.get() - receipts
            );
            for round in 0..warm + rounds {
                let (down, up) = inputs(mode).unzip();
                let edges = usize::from(down.is_some()) * 2;
                let draws = counts.draws.get();
                let cells = counts.built.get();
                let pre = counts.prepainted.get();
                let clicks = counts.clicks.get();
                let epoch = 2 * round + 1;
                let down_ns = down.map_or(0, |event| {
                    timed(measure, || {
                        w.dispatch_event(event, cx);
                    })
                });
                let first = timed(measure, || redraw(w, cx, epoch, false));
                let hash1 = counts.checksum.get();
                let second = timed(measure, || redraw(w, cx, epoch + 1, false));
                let hash2 = counts.checksum.get();
                assert_eq!(counts.clicks.get(), clicks);
                let up_ns = up.map_or(0, |event| {
                    timed(measure, || {
                        w.dispatch_event(event, cx);
                    })
                });
                let work = (
                    counts.draws.get() - draws,
                    counts.built.get() - cells,
                    counts.prepainted.get() - pre,
                    counts.clicks.get() - clicks,
                );
                assert_eq!(
                    work,
                    (2, 2 * CELLS, 2 * CELLS, edges / 2),
                    "{mode} round {round}"
                );
                if edges != 0 {
                    assert_eq!(counts.last.get(), Some((TARGET, epoch + 1)));
                }
                assert!(view.read(cx).focus.is_focused(w));
                assert!(!cx.has_active_drag());
                output.push((
                    mode,
                    round,
                    round < warm,
                    work,
                    edges,
                    first,
                    second,
                    down_ns,
                    up_ns,
                    hash1,
                    hash2,
                ));
            }
        }
    });
    cx.run_until_parked();
    idle(cx);
    // Separate semantic sentinel. Deliberately different delivery is outside all measured rows.
    for mode in ["pointer", "space"] {
        cx.update(|w, cx| {
            let before = counts.clicks.get();
            let (down, up) = inputs(mode).unwrap();
            w.dispatch_event(down, cx);
            redraw(w, cx, 10001, true);
            redraw(w, cx, 10002, false);
            w.dispatch_event(up, cx);
            let stale = counts.clicks.get() - before;
            assert_eq!(stale, usize::from(arm == "stock"));
            let (down, up) = inputs(mode).unwrap();
            w.dispatch_event(down, cx);
            w.dispatch_event(up, cx);
            assert_eq!(counts.clicks.get() - before - stale, 1);
            assert_eq!(counts.last.get(), Some((TARGET, 10002)));
            println!("GAP {mode} {stale} 1");
        });
    }
    for (mode, round, warm, (draws, cells, pre, clicks), edges, first, second, down, up, h1, h2) in
        output
    {
        println!(
            "ROW {mode},{round},{},{draws},{cells},{pre},{edges},{clicks},{first},{second},{down},{up},{h1},{h2}",
            usize::from(warm)
        );
    }
}
