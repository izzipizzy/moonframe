//! A real headless Rune window. Read the CPU paint instances after each
//! step of the race, independently of the workspace's latest provider stamp.
// keep-sorted start
mod feed;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod interactive;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod review;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod scale;
mod window_agent;
// keep-sorted end

use {
    crate::{
        Ui, on_key, poll,
        tests::{FRAME, folder, inbox::feed::Feed, rect_of},
        view,
    },
    moonframe_core::{Data, perf::ProviderRevision},
    rune::{Env, Key, KeyEvent, Mods, Runtime},
    std::{fs, sync::mpsc},
    tracing_subscriber::{Layer, filter::filter_fn, layer::SubscriberExt},
};

const SHELL: &str = r#"return mod {
    view = function() return ui.row { grow=true, gap="none", ui.mount "left", ui.mount "right" } end
}"#;

const OWNER: &str = r#"
local conversations = use "conversation-list"
local topic = "TOPIC"
return mod {
    init = function() return {} end,
    update = function(state, msg)
        if msg.msg == "cursor" then state.cursor = state.selected; return state end
        if msg.msg == "activate" then state.activated = state.cursor; return state end
        state.selected = msg.select
        return state, {{to = "provider:" .. topic, msg = {open = msg.select}}}
    end,
    view = function(state, app)
        return ui.column { width=400, gap="none",
            ui.input { id="search", keys={down="cursor", up="activate"} },
            ui.column { height=384,
                conversations { list_id="threads", conversations=app[topic] or {},
                    action="inbox.open", selected=state.selected },
            },
        }
    end,
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Marker {
    owner: &'static str,
    revision: ProviderRevision,
    preview: &'static str,
}

const fn marker(owner: &'static str, request: u64, preview: &'static str) -> Marker {
    Marker {
        owner,
        revision: ProviderRevision {
            request,
            generation: request,
        },
        preview,
    }
}

const MARKERS: &[Marker] = &[
    marker("left", 1, "XX"),
    marker("left", 2, "XXXX"),
    marker("left", 3, "XXXXXX"),
    marker("right", 1, "XXXXXXXX"),
    marker("right", 2, "XXXXXXXXXX"),
];

fn position(window: &Runtime<Ui>, owner: &str) -> (String, rune::ScrollPos) {
    let lists = window.state.lists.borrow();
    let (key, list) = lists
        .iter()
        .find(|(_, list)| list.owner == owner && list.id == "threads")
        .unwrap();
    (key.clone(), list.seen.get())
}

fn click(window: &mut Runtime<Ui>, owner: &str, text: Option<&str>) {
    let [x, y, w, h] = rect_of(window, |el| {
        (el.rect[0] < 400.) == (owner == "left")
            && match text {
                Some(name) => el.text.as_deref() == Some(name),
                None => el.role == "textbox",
            }
    });
    window.pointer_down(x + w / 2., y + h / 2.);
    window.pointer_up(x + w / 2., y + h / 2.);
}

fn key(window: &mut Runtime<Ui>, key: Key) {
    window.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
}

fn focused(window: &Runtime<Ui>, owner: &str) {
    let fields = window.state.fields.borrow();
    let keys: Vec<_> = fields
        .iter()
        .filter(|(_, f)| f.edit.focused)
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(keys, [format!("{owner}:search")]);
    let focused: Vec<_> = window
        .elements()
        .into_iter()
        .filter(|el| el.focused)
        .map(|el| (el.role, el.rect[0] < 400.))
        .collect();
    assert_eq!(focused, [("textbox", owner == "left")]);
}

fn check(window: &Runtime<Ui>, owner: &str, request: u64, prepend: usize) {
    let first = if owner == "left" {
        50000
    } else {
        50002
    };
    let inset = if owner == "left" {
        11.
    } else {
        23.
    };
    let ws = window.state.workspace();
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let state = ws.slot(owner).unwrap().state().unwrap().unwrap();
    assert_eq!(
        state.get("selected"),
        Some(&Data::String(format!("thread/{}", first + 4)))
    );
    assert_eq!(
        state.get("cursor"),
        Some(&Data::String(format!("thread/{}", first + 2)))
    );
    assert_eq!(ws.outbox_targets().collect::<Vec<_>>(), [
        "left", "left", "right", "right"
    ]);
    let list = ws.list(owner, "threads").unwrap();
    assert_eq!(list.count, 100_000 + prepend);
    let pos = position(window, owner).1;
    assert_eq!(pos.viewport[1], 384.);
    assert_eq!(
        pos.offset[1],
        (first + prepend) as f32 * 64. + inset,
        "{owner}"
    );
    for index in first..first + 7 {
        let action = list.rows[index + prepend - list.start]
            .semantic_action()
            .unwrap();
        assert_eq!(action.action, "inbox.open");
        assert_eq!(action.id, format!("thread/{index}"));
    }
    assert_eq!(
        ws.host_revision(owner),
        Some(ProviderRevision {
            request,
            generation: request
        })
    );
}

fn visible_names(window: &Runtime<Ui>) -> Vec<(String, [f32; 4])> {
    window
        .elements()
        .into_iter()
        .filter_map(|el| {
            let name = el.text?;
            (name.starts_with("thread/") && el.visible[2] > 0. && el.visible[3] > 0.)
                .then_some((name, el.visible))
        })
        .collect()
}

#[derive(Default)]
struct Frames {
    seq: u64,
    seen: Vec<(u64, Marker)>,
}

impl Frames {
    fn step(&mut self, window: &mut Runtime<Ui>) {
        window.frame(FRAME);
        self.observe(window);
    }

    // Only the driver steps the runtime. The observer gets a shared reference
    // after paint and never requests work. At 1x, instance and element bounds
    // are in the same units. Each synthetic preview is a distinct run of Xs.
    fn observe(&mut self, window: &Runtime<Ui>) {
        self.seq += 1;
        let elements = window.elements();
        for (owner, left) in [("left", true), ("right", false)] {
            let mut rows = elements.iter().filter_map(|el| {
                let [x, y, w, h] = el.visible;
                if (x < 400.) != left || w <= 0. || h <= 0. || el.opacity <= 0. {
                    return None;
                }
                let text = el.text.as_deref()?;
                let marker = MARKERS.iter().find(|m| m.preview == text)?;
                assert_eq!(marker.owner, owner);
                assert_ne!((owner, marker.revision.request), ("left", 2));
                if el.visible != el.rect {
                    return None;
                }
                let glyphs = window
                    .instances
                    .iter()
                    .filter(|i| {
                        if !rune::compose::is_glyph(i) || i.fill[3] <= 0. {
                            return false;
                        }
                        let [a, b, width, height] = i.rect;
                        let [l, t, r, d] = i.clip;
                        let (cx, cy) = (a + width / 2., b + height / 2.);
                        (x..x + w).contains(&cx)
                            && (y..y + h).contains(&cy)
                            && (l..r).contains(&cx)
                            && (t..d).contains(&cy)
                    })
                    .count();
                assert_eq!(
                    glyphs,
                    text.len(),
                    "frame {} {owner} {:?}",
                    self.seq,
                    el.visible
                );
                Some(*marker)
            });
            let Some(stamp) = rows.next() else {
                continue;
            };
            assert!(rows.all(|row| row == stamp));
            let ws = window.state.workspace();
            let input = ws.slot(owner).unwrap().drawn_input(owner).unwrap();
            assert_eq!(stamp.revision, input.revision);
            assert!(input.worker.is_some());
            if self.seen.iter().any(|(_, s)| *s == stamp) {
                continue;
            }
            tracing::trace!(
                target: "moonframe::interaction",
                renderer="rune", window="headless-main", frame=self.seq, owner,
                stage="paint", worker=?input.worker, dispatch=?input.dispatch,
                request=stamp.revision.request, generation=stamp.revision.generation
            );
            self.seen.push((self.seq, stamp));
        }
    }
}

#[test]
fn two_inboxes_keep_focus_scroll_and_paint_independent() {
    // The targeted test with --nocapture prints just its own paint records.
    let layer = tracing_subscriber::fmt::layer()
        .with_test_writer()
        .without_time()
        .with_ansi(false)
        .with_filter(filter_fn(|meta| {
            meta.target() == "moonframe::interaction" && meta.module_path() == Some(module_path!())
        }));
    let _trace = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
    let dir = folder(SHELL);
    for owner in ["left", "right"] {
        let path = dir.path().join("mods").join(owner);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("main.luau"), OWNER.replace("TOPIC", owner)).unwrap();
    }
    let mut ui = Ui::open(dir.path().to_owned(), None);
    for owner in ["left", "right"] {
        assert!(ui.workspace_mut().trace_view(owner, true));
    }
    let (events, rx) = mpsc::channel();
    ui.events = Some(rx);
    let left = Feed::start("left", events.clone());
    let right = Feed::start("right", events);
    let mut window = Runtime::new(ui, view, (800., 600.), Env::new(true, 1.));
    window.poll = Some(poll);
    window.on_key = Some(on_key);
    let mut frames = Frames::default();

    frames.step(&mut window);
    frames.step(&mut window);
    assert!(
        window.state.workspace().problems().is_empty(),
        "{:?}",
        window.state.workspace().problems()
    );
    for (owner, first, inset) in [("left", 50000, 11.), ("right", 50002, 23.)] {
        let (handle, _) = position(&window, owner);
        window.update(|_, tx| tx.scroll_to_instant(handle, 0., first as f32 * 64. + inset));
        frames.step(&mut window);
        frames.step(&mut window);
        click(&mut window, owner, Some(&format!("thread/{}", first + 2)));
        frames.step(&mut window);
        click(&mut window, owner, None);
        frames.step(&mut window);
        focused(&window, owner);
        key(&mut window, Key::Down);
        frames.step(&mut window);
        click(&mut window, owner, Some(&format!("thread/{}", first + 4)));
        frames.step(&mut window);
    }
    click(&mut window, "right", None);
    frames.step(&mut window);
    focused(&window, "right");
    check(&window, "left", 1, 0);
    check(&window, "right", 1, 0);
    let worker = |owner: &str| {
        window
            .state
            .workspace()
            .slot(owner)
            .unwrap()
            .drawn_input(owner)
            .unwrap()
            .worker
            .unwrap()
    };
    let (left_worker, right_worker) = (worker("left"), worker("right"));
    assert_ne!(left_worker, right_worker);
    let before = frames.seq;
    let names = visible_names(&window);
    assert!(
        names
            .iter()
            .any(|(name, rect)| name == "thread/50004" && rect[0] < 400.)
    );
    assert!(
        names
            .iter()
            .any(|(name, rect)| name == "thread/50004" && rect[0] >= 400.)
    );
    left.request(3);
    left.wait();
    right.request(2);
    right.wait();
    left.request(1);
    frames.step(&mut window);
    focused(&window, "right");
    check(&window, "left", 1, 0);
    check(&window, "right", 2, 2);
    assert_eq!(visible_names(&window), names);
    assert!(!window.update_if(|ui, tx| poll(ui, 0., tx)));
    left.release();
    frames.step(&mut window);
    focused(&window, "right");
    check(&window, "left", 3, 1);
    check(&window, "right", 2, 2);
    assert_eq!(visible_names(&window), names);
    let views = window.state.workspace().views_run();
    assert!(!window.update_if(|ui, tx| poll(ui, 0., tx)));
    assert_eq!(window.state.workspace().views_run(), views);
    for (owner, worker, winner) in [("left", left_worker, 3), ("right", right_worker, 2)] {
        let ws = window.state.workspace();
        let slot = ws.slot(owner).unwrap();
        assert_eq!(slot.drawn_input(owner).unwrap().worker, Some(worker));
        let requests: Vec<_> = slot
            .view_history()
            .filter_map(|s| s.source_revision.map(|r| r.request))
            .collect();
        assert_eq!(requests, [1, winner]);
    }
    key(&mut window, Key::Up);
    frames.step(&mut window);
    click(&mut window, "left", None);
    frames.step(&mut window);
    focused(&window, "left");
    key(&mut window, Key::Up);
    frames.step(&mut window);
    for (owner, id) in [("left", "thread/50002"), ("right", "thread/50004")] {
        let state = window
            .state
            .workspace()
            .slot(owner)
            .unwrap()
            .state()
            .unwrap()
            .unwrap();
        assert_eq!(state.get("activated"), Some(&Data::from(id)));
    }
    let paints: Vec<_> = frames
        .seen
        .iter()
        .map(|(frame, s)| (*frame, s.owner, s.revision.request))
        .collect();
    assert_eq!(paints, [
        (1, "left", 1),
        (1, "right", 1),
        (before + 1, "right", 2),
        (before + 2, "left", 3)
    ]);
    let effects = window.state.workspace_mut().take_outbox();
    let expected = [
        ("left", "thread/50002"),
        ("left", "thread/50004"),
        ("right", "thread/50004"),
        ("right", "thread/50006"),
    ];
    assert_eq!(effects.len(), expected.len());
    for ((to, from, msg), (owner, id)) in effects.into_iter().zip(expected) {
        assert_eq!((to.as_str(), from.as_str()), (owner, owner));
        assert_eq!(msg, Data::map([("open", Data::from(id))]));
    }
}

#[test]
fn growth_alone_does_not_move_the_viewport() {
    // Same real provider update, different projections of the new rows.
    let shell = r#"return mod {
        view = function(_, app)
            local rows = app.left or {}
            local mode = "MODE"
            return ui.column { grow=true, ui.list {
                id="threads", height=384, count=#rows, row_height=64,
                row=function(i)
                    local id = rows[i].id
                    if mode == "append" then id = "thread/" .. (i-1) end
                    if mode == "duplicate" and #rows > 100000 and i == 2 then id = "thread/5" end
                    return ui.row {semantic={action="inbox.open", id=id}, msg=id, ui.text(id)}
                end,
            }}
        end,
    }"#;
    for (mode, offset, added) in [
        ("top", 0., 2),
        ("append", 331., 2),
        ("duplicate", 331., 2),
        ("outside", 331., 100),
    ] {
        let dir = folder(&shell.replace("MODE", mode));
        let mut ui = Ui::open(dir.path().to_owned(), None);
        let (events, rx) = mpsc::channel();
        ui.events = Some(rx);
        let feed = Feed::start("left", events);
        let mut window = Runtime::new(ui, view, (400., 600.), Env::new(true, 1.));
        window.poll = Some(poll);
        window.frame(FRAME);
        let (handle, _) = position(&window, moonframe_core::SHELL);
        window.update(|_, tx| tx.scroll_to_instant(handle, 0., offset));
        window.frame(FRAME);
        assert_eq!(position(&window, moonframe_core::SHELL).1.offset[1], offset);
        feed.request(added);
        feed.wait();
        window.frame(FRAME);
        let ws = window.state.workspace();
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        assert_eq!(
            ws.list(moonframe_core::SHELL, "threads").unwrap().count,
            100_000 + added
        );
        assert_eq!(
            position(&window, moonframe_core::SHELL).1.offset[1],
            offset,
            "{mode}"
        );
    }
}

#[test]
fn wheel_keeps_edge_rows_painted_and_clickable_before_the_next_poll() {
    let dir = folder(
        r#"
        return mod {
            init = function() return {} end,
            update = function(state, id)
                return state, {{to="provider:test", msg=id}}
            end,
            view = function()
                return ui.list { grow=true, id="threads", count=100000, row_height=64,
                    row=function(i)
                        local id = "item/" .. i
                        return ui.row { msg=id, ui.text(id) }
                    end,
                }
            end,
        }
    "#,
    );
    let ui = Ui::open(dir.path().to_owned(), None);
    let mut window = Runtime::new(ui, view, (400., 384.), Env::new(true, 1.));
    window.poll = Some(poll);
    window.frame(FRAME);
    let mut offset = 0;
    window.wheel_began();
    // Cross both edges of the built window, including a reversal. Inspect
    // the frame that scrolled, before an extra poll can fill a gap.
    for delta in [137, -137] {
        let y = if delta > 0 {
            378
        } else {
            6
        };
        for step in 1..=40 {
            offset += delta;
            window.wheel_xy(180., 192., 0., -delta as f32);
            window.frame(FRAME);
            assert_eq!(
                position(&window, moonframe_core::SHELL).1.offset[1],
                offset as f32
            );
            let expected = format!("item/{}", (offset + y) / 64 + 1);
            let elements = window.elements();
            assert!(
                elements.iter().any(|el| {
                    el.text.as_deref() == Some(&expected)
                        && el.parent.and_then(|p| elements.get(p)).is_some_and(|row| {
                            let [_, top, _, height] = row.visible;
                            top <= y as f32 && (y as f32) < top + height
                        })
                }),
                "missing {expected} at {offset}"
            );
            if step == 28 {
                window.pointer_down(180., y as f32);
                window.pointer_up(180., y as f32);
                window.frame(FRAME);
                assert_eq!(window.state.workspace_mut().take_outbox(), vec![(
                    "test".to_owned(),
                    moonframe_core::SHELL.to_owned(),
                    Data::from(expected.as_str())
                )]);
            }
        }
    }
    window.wheel_ended();
}
