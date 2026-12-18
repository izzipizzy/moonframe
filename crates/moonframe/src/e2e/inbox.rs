//! The two-inbox replay at GPUI's focus, scrolling and scene boundaries.
// keep-sorted start
mod feed;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod interactive;
mod restart;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod review;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod scale;
mod trace;
// keep-sorted end

use {
    crate::{
        app::{MainWindow, main_windows},
        e2e::{Hub, Natives, Registry, Root, TestAppContext, Window, folder, open_with_root},
    },
    feed::{COLORS, COUNT, Feed},
    gpui_kit::{
        AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, ParentElement as _,
        Pixels, Render, ScrollDelta, ScrollEvent, Styled as _, TouchPhase, canvas, div, point, px,
    },
    moonframe_core::{Data, Node, perf::ProviderRevision},
    moonframe_providers::Event,
    std::{cell::RefCell, fs, rc::Rc, time::Duration},
};

const OWNER: [&str; 2] = ["left", "right"];
const FIRST: [usize; 2] = [50000, 50002];
const INSET: [f32; 2] = [11., 23.];
const SHELL: &str = r#"
return mod {
    init = function() return 384 end,
    update = function(_, height) return height end,
    view = function(height)
        return ui.row { height = height, gap = "none", ui.mount "left", ui.mount "right" }
    end,
}
"#;
const INBOX: &str = r#"
local conversations = use "conversation-list"
return mod {
    init = function() return { hits = 0 } end,
    update = function(state, msg)
        if msg == "cursor" then
            local id = tonumber(string.match(state.cursor or state.selected, "^thread/(%d+)$"))
            state.cursor = `thread/{id - 1}`
            state.hits += 1
        elseif msg == "activate" then
            state.open = state.cursor
        else
            state.selected = msg.select
            state.clicks = (state.clicks or 0) + 1
        end
    end,
    view = function(state, app)
        return ui.column { class = "TOPIC", width = 360,
            keys = { up = "cursor", enter = "activate" },
            conversations {
                list_id = "threads", action = "inbox.open",
                conversations = app.TOPIC or {}, selected = state.selected,
            },
        }
    end,
}
"#;

#[derive(Debug, PartialEq)]
struct Avatar {
    side: usize,
    request: u64,
    thread: usize,
    bounds: Bounds<Pixels>,
}

#[derive(Default)]
struct Scenes {
    frame: usize,
    painted: Vec<Avatar>,
    first: Vec<(u64, usize, usize, u64)>,
}

impl Scenes {
    fn observe(&mut self, window: &gpui_kit::Window, cx: &gpui_kit::App) {
        self.frame += 1;
        self.painted.clear();
        for quad in window.painted_quads() {
            let Some(color) = quad.background.as_solid() else {
                continue;
            };
            let rgb = color.to_rgb();
            let channel = |value: f32| (value * 255.).round() as u8;
            let bounds = quad.bounds.map(|v| px(v.0 / window.scale_factor()));
            if bounds.size.width != px(32.) || bounds.size.height != px(32.) {
                continue;
            }
            let red = channel(rgb.r);
            let Some((side, index)) = COLORS.iter().enumerate().find_map(|(side, palette)| {
                palette
                    .iter()
                    .position(|&tag| tag == (red & !1))
                    .map(|i| (side, i))
            }) else {
                continue;
            };
            let request = u64::try_from(index).unwrap() + 1;
            let thread = usize::from(u16::from_be_bytes([channel(rgb.g), channel(rgb.b)]))
                + (usize::from(red & 1) << 16);
            assert_ne!((side, request), (0, 2), "stale avatar reached paint");
            self.painted.push(Avatar {
                side,
                request,
                thread,
                bounds,
            });
            if !self
                .first
                .iter()
                .any(|&(_, _, s, r)| (s, r) == (side, request))
            {
                self.record(window, cx, side, request);
            }
        }
    }

    fn record(&mut self, window: &gpui_kit::Window, cx: &gpui_kit::App, side: usize, request: u64) {
        let [app] = &main_windows(cx)[..] else {
            panic!("expected one GPUI window")
        };
        let owner = OWNER[side];
        let slot = app.read(cx).workspace.slot(owner).unwrap();
        let input = slot.drawn_input(owner).unwrap();
        assert_eq!(input.revision, ProviderRevision {
            request,
            generation: request
        });
        let id = window.window_handle().window_id().as_u64();
        self.first.push((id, self.frame, side, request));
        tracing::info!(target: "moonframe::interaction", renderer = "gpui", window = id,
            frame = self.frame, owner, stage = "painted_scene", worker = ?input.worker,
            dispatch = ?input.dispatch, request, generation = input.revision.generation);
    }
}

// Only this test wraps the main view. Defer from paint until GPUI swaps
// scenes, without registering a next-frame callback or dirtying the view.
struct Observed(Entity<MainWindow>, Rc<RefCell<Scenes>>);
impl Render for Observed {
    fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
        let scenes = self.1.clone();
        div().size_full().child(self.0.clone()).child(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    window.defer(cx, move |window, cx| {
                        scenes.borrow_mut().observe(window, cx)
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

fn drain(window: &mut Window<'_>, event: Event) {
    window.cx.update(|_, cx| Hub::drain_event(event, cx));
    window.cx.run_until_parked();
}

fn check(window: &mut Window<'_>, scenes: &Scenes, requests: [u64; 2], inserted: [usize; 2]) {
    for (side, owner) in OWNER.into_iter().enumerate() {
        let pane = window.bounds(owner);
        let request = requests[side];
        let first = FIRST[side];
        window.cx.read_entity(&window.app, |app, _| {
            let ws = &app.workspace;
            assert_eq!(
                ws.host_revision(owner),
                Some(ProviderRevision {
                    request,
                    generation: request
                })
            );
            let slot = ws.slot(owner).unwrap();
            let input = slot.drawn_input(owner).unwrap();
            assert_eq!(Some(input.revision), ws.host_revision(owner));
            assert!(input.worker.is_some());
            assert_eq!(
                slot.view_history()
                    .filter_map(|sample| sample.source_revision.map(|stamp| stamp.request))
                    .collect::<Vec<_>>(),
                if request == 1 {
                    vec![1]
                } else {
                    vec![1, request]
                }
            );
            let list = ws.list(owner, "threads").unwrap();
            assert_eq!(list.count, COUNT + inserted[side]);
            let state = slot.state().unwrap().unwrap();
            assert_eq!(
                state.get("selected"),
                Some(&Data::String(format!("thread/{}", first + 4)))
            );
            assert_eq!(
                state.get("cursor"),
                Some(&Data::String(format!("thread/{}", first + 2)))
            );
            assert_eq!(state.get("hits"), Some(&Data::Integer(2)));
            for offset in 0..7 {
                let row = &list.rows[first + inserted[side] + offset - list.start];
                let action = row.semantic_action().unwrap();
                assert_eq!(action.action, "inbox.open");
                assert_eq!(action.id, format!("thread/{}", first + offset));
                assert_eq!(
                    matches!(row, Node::Stack(stack) if stack.selected),
                    offset == 4
                );
            }
        });
        check_avatars(scenes, pane, side, request, 6);
    }
}

fn check_avatars(
    scenes: &Scenes,
    pane: Bounds<Pixels>,
    side: usize,
    request: u64,
    full_rows: usize,
) {
    let first = FIRST[side];
    let owner = OWNER[side];
    assert_eq!(pane.size.height, px(full_rows as f32 * 64.));
    let rows = scenes
        .painted
        .iter()
        .filter(|a| a.side == side)
        .collect::<Vec<_>>();
    assert!(!rows.is_empty(), "no avatars: {:?}", scenes.painted);
    for row in &rows {
        assert_eq!(row.request, request);
        assert!(pane.intersects(&row.bounds), "{pane:?} {row:?}");
        let relative = row.bounds.center().y - pane.top();
        assert_eq!(
            relative,
            px((row.thread as f32 - first as f32) * 64. + 32. - INSET[side]),
            "{owner} {row:?}"
        );
    }
    // The last avatar starts 16 points into the partial row. Only
    // the right-hand 23-point sliver intersects it.
    let visible = full_rows + usize::from(INSET[side] > 16.);
    let mut ids = rows.iter().map(|row| row.thread).collect::<Vec<_>>();
    // A rounded avatar may contribute multiple quads with the same bounds.
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids, (first..first + visible).collect::<Vec<_>>());
}

#[gpui_kit::test]
fn independent_inbox_frames(cx: &mut TestAppContext) {
    exercise(cx, None);
}

#[gpui_kit::test]
fn traced_delivery_to_build(cx: &mut TestAppContext) {
    exercise(cx, Some(trace::Trace::default()));
}

fn exercise(cx: &mut TestAppContext, trace: Option<trace::Trace>) {
    // Keep the scene subscriber alive underneath the optional trace. With
    // only one dispatcher, tracing-core caches interest from whichever
    // thread first hits a callsite, including unrelated test workers.
    let _scenes = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_env_filter("moonframe::interaction=info")
            .without_time()
            .with_ansi(false)
            .with_test_writer()
            .finish(),
    );
    let _capture = trace.as_ref().map(trace::Trace::install);
    let dir = folder(SHELL);
    for owner in OWNER {
        let path = dir.path().join("mods").join(owner);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("main.luau"), INBOX.replace("TOPIC", owner)).unwrap();
    }
    let scenes = Rc::new(RefCell::new(Scenes::default()));
    let workspace = crate::capabilities::open_for_window(dir.path(), false, None);
    let mut window = open_with_root(
        cx,
        workspace,
        dir,
        Registry::default(),
        Natives::default(),
        |main, window, cx| {
            let observed = cx.new(|_| Observed(main, scenes.clone()));
            Root::new(observed, window, cx)
        },
    );
    window.cx.run_until_parked();
    window
        .cx
        .simulate_resize(gpui_kit::size(px(860.), px(800.)));
    window.cx.run_until_parked();
    // GPUI's scrollbar fades use wall time independently of the test executor.
    // Isolate frame demand from content and input, with no fade or idle hold.
    window.cx.update(|_, cx| {
        let base = gpui_kit::base::Theme::global_mut(cx);
        let still =
            gpui_kit::component::scroll::ScrollbarMotion::default().with_idle(Duration::ZERO);
        base.scrollbar = base.scrollbar.clone().with_motion(still);
    });
    window.app.update(window.cx, |app, _| {
        for owner in OWNER {
            assert!(app.workspace.trace_view(owner, true));
        }
    });
    let [left, right] = [Feed::start(0), Feed::start(1)];
    drain(&mut window, left.wake());
    drain(&mut window, right.wake());
    window.cx.read_entity(&window.app, |app, _| {
        assert!(
            app.workspace.problems().is_empty(),
            "{:?}",
            app.workspace.problems()
        )
    });
    let workers = |window: &Window<'_>| {
        window.cx.read_entity(&window.app, |app, _| {
            OWNER.map(|owner| {
                app.workspace
                    .slot(owner)
                    .unwrap()
                    .drawn_input(owner)
                    .unwrap()
                    .worker
                    .unwrap()
            })
        })
    };
    let id = window
        .cx
        .update(|window, _| window.window_handle().window_id().as_u64());
    let initial_workers = workers(&window);
    assert_ne!(initial_workers[0], initial_workers[1]);
    let handles = [0, 1].map(|side| {
        let owner = OWNER[side];
        let pane = window.bounds(owner);
        window.cx.simulate_event(ScrollEvent {
            position: pane.center(),
            delta: ScrollDelta::Pixels(point(
                px(0.),
                px(-(FIRST[side] as f32 * 64. + INSET[side])),
            )),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: Default::default(),
        });
        window.cx.run_until_parked();
        window.cx.simulate_click(
            point(
                pane.center().x,
                pane.top() + px(4. * 64. + 32. - INSET[side]),
            ),
            Modifiers::none(),
        );
        window.cx.run_until_parked();
        let handle = window.cx.update(|window, cx| window.focused(cx).unwrap());
        window.cx.simulate_keystrokes("up up");
        window.cx.run_until_parked();
        handle
    });
    assert_ne!(handles[0], handles[1]);
    check(&mut window, &scenes.borrow(), [1, 1], [0, 0]);
    left.prepend(3);
    let stale = left.wake();
    right.prepend(2);
    let winner = right.wake();
    left.prepend(1);
    assert_eq!(
        window
            .cx
            .update(|window, cx| window.simulate_next_frame(cx)),
        0
    );
    let frame = scenes.borrow().frame;
    let reads_left = left.reads();
    if let Some(trace) = &trace {
        trace.take();
    }
    drain(&mut window, stale);
    assert_eq!(scenes.borrow().frame, frame);
    check(&mut window, &scenes.borrow(), [1, 1], [0, 0]);
    let right_before = right.reads();
    drain(&mut window, winner);
    assert_eq!(scenes.borrow().frame, frame + 1);
    check(&mut window, &scenes.borrow(), [1, 2], [0, 2]);
    assert_eq!(left.reads(), reads_left);
    assert!(window.cx.update(|window, _| handles[1].is_focused(window)));
    let reads = right.reads();
    drain(&mut window, left.finish());
    assert_eq!(scenes.borrow().frame, frame + 2);
    let winner_reads = [left.reads() - reads_left, right.reads() - right_before];
    let built = window.cx.read_entity(&window.app, |app, _| {
        OWNER.map(|owner| app.workspace.list(owner, "threads").unwrap().rows.len())
    });
    if let Some(trace) = &trace {
        trace.check(id, initial_workers);
    }
    assert_eq!(winner_reads, built);
    assert!(
        built
            .into_iter()
            .all(|rows| rows <= moonframe_core::ListWindow::FIRST.len)
    );
    eprintln!("winner reads {winner_reads:?}");
    assert_eq!(workers(&window), initial_workers);
    check(&mut window, &scenes.borrow(), [3, 2], [1, 2]);
    assert_eq!(right.reads(), reads);
    assert!(window.cx.update(|window, _| handles[1].is_focused(window)));
    window.cx.simulate_keystrokes("enter");
    window.cx.run_until_parked();
    window.cx.read_entity(&window.app, |app, _| {
        let state = |owner| app.workspace.slot(owner).unwrap().state().unwrap().unwrap();
        assert!(state("left").get("open").is_none());
        assert_eq!(
            state("right").get("open"),
            Some(&Data::from("thread/50004"))
        );
    });
    let pane = window.bounds("left");
    window.cx.simulate_click(
        point(pane.center().x, pane.top() + px(4. * 64. + 32. - INSET[0])),
        Modifiers::none(),
    );
    window.cx.run_until_parked();
    assert!(window.cx.update(|window, _| handles[0].is_focused(window)));
    window.cx.simulate_keystrokes("enter");
    window.cx.run_until_parked();
    window.cx.read_entity(&window.app, |app, _| {
        for (side, owner) in OWNER.into_iter().enumerate() {
            let state = app.workspace.slot(owner).unwrap().state().unwrap().unwrap();
            assert_eq!(
                state.get("open"),
                Some(&Data::String(format!("thread/{}", FIRST[side] + 2)))
            );
        }
    });
    assert_eq!(
        window
            .cx
            .update(|window, cx| window.simulate_next_frame(cx)),
        0
    );
    let frames = scenes.borrow().frame;

    assert_eq!(
        scenes
            .borrow()
            .first
            .iter()
            .map(|&(w, _, s, r)| (w, s, r))
            .collect::<Vec<_>>(),
        [(id, 0, 1), (id, 1, 1), (id, 1, 2), (id, 0, 3)]
    );
    let work = |window: &Window<'_>| {
        window.cx.read_entity(&window.app, |app, _| {
            (
                app.workspace.views_run(),
                app.views.layers().frames(),
                left.reads(),
                right.reads(),
            )
        })
    };
    if let Some(trace) = &trace {
        trace.take();
    }
    let idle = work(&window);
    window.cx.executor().advance_clock(Duration::from_secs(1));
    window.cx.run_until_parked();
    assert_eq!(scenes.borrow().frame, frames);
    assert_eq!(work(&window), idle);
    if let Some(trace) = &trace {
        assert!(trace.take().is_empty());
    }
    assert_eq!(
        window
            .cx
            .update(|window, cx| window.simulate_next_frame(cx)),
        0
    );

    // Changing only the shell exposes buffered rows without resizing the
    // window. The very first scene and its hit targets must agree.
    let viewport = window.cx.update(|window, _| window.viewport_size());
    let target = point(pane.center().x, pane.top() + px(9. * 64. + 32. - INSET[0]));
    let selections = |window: &Window<'_>| {
        window.cx.read_entity(&window.app, |app, _| {
            OWNER.map(|owner| {
                let Some(Ok(state)) = app.workspace.slot(owner).and_then(|slot| slot.state())
                else {
                    panic!("missing {owner} state")
                };
                (state.get("selected").cloned(), state.get("clicks").cloned())
            })
        })
    };
    let before = selections(&window);
    let Some(clicks) = before[0].1.as_ref().and_then(Data::as_i64) else {
        panic!("missing initial selection clicks")
    };
    for full_rows in [10, 6] {
        let frame = scenes.borrow().frame;
        let reads = [left.reads(), right.reads()];
        window.app.update(window.cx, |app, cx| {
            app.deliver(
                moonframe_core::SHELL,
                Data::Integer((full_rows * 64) as i64),
                cx,
            );
        });
        window.cx.run_until_parked();
        assert_eq!(scenes.borrow().frame, frame + 1);
        assert_eq!(
            window.cx.update(|window, _| window.viewport_size()),
            viewport
        );
        assert_eq!([left.reads(), right.reads()], reads);
        assert!(window.cx.update(|window, _| handles[0].is_focused(window)));
        for (side, owner) in OWNER.into_iter().enumerate() {
            check_avatars(
                &scenes.borrow(),
                window.bounds(owner),
                side,
                [3, 2][side],
                full_rows,
            );
        }
        window.cx.simulate_click(target, Modifiers::none());
        window.cx.run_until_parked();
        let after = selections(&window);
        assert_eq!(
            after[0],
            (
                Some(Data::String(format!("thread/{}", FIRST[0] + 9))),
                Some(Data::Integer(clicks + 1))
            )
        );
        assert_eq!(after[1], before[1]);
    }
}
