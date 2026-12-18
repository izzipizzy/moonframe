//! A delayed wake from the previous worker must lose even with identical counters.
use {
    crate::{
        app::{MoonframeApp, main_windows},
        e2e::{Window, inbox::drain, open},
        open_main_window,
    },
    gpui_kit::{Bounds, Entity, Modifiers, TestAppContext, VisualTestContext, px},
    moonframe_core::{Data, SHELL, perf::ProviderRevision},
    moonframe_providers::{
        Event, Handle, Publish,
        latest::{Latest, Revision},
    },
    std::{
        path::Path,
        sync::{Arc, mpsc},
        time::Duration,
    },
};

const PAGE: &str = r##"
return mod {
    init = function() return { hits = 0 } end,
    update = function(state) state.hits += 1 end,
    styles = {
        [".initial"] = { background = "#ffff00" },
        [".stale"] = { background = "#ff0000" },
        [".restart"] = { background = "#0000ff" },
        [".winner"] = { background = "#00ff00" },
    },
    view = function(state, app)
        return ui.column { class = "reader", keys = { enter = "hit" },
            ui.row { class = app.feed or "empty", width = 80 + 10 * state.hits, height = 40 },
            ui.text(tostring(state.hits)),
        }
    end,
}
"##;

// Keep the revision alongside the undrained wake so even the rejected
// publication's actual worker and stamp are observable.
struct Feed {
    job: Latest<&'static str>,
    events: mpsc::Receiver<Event>,
    revisions: mpsc::Receiver<Revision>,
}

impl Feed {
    fn start(initial: &'static str) -> Self {
        let (send, events) = mpsc::channel();
        let (published, revisions) = mpsc::channel();
        let handle = Handle::with_publish(
            "feed",
            Path::new("."),
            Data::Nil,
            Arc::new(move |event| send.send(event).unwrap()),
            Publish::Latest,
        );
        let job = Latest::start(
            "feed",
            initial,
            |name, _, _| Some(Data::from(name)),
            move |data, revision| {
                handle.publish_revision(data, revision.clone());
                published.send(revision).unwrap();
            },
        )
        .unwrap();
        Self {
            job,
            events,
            revisions,
        }
    }

    fn next(&self) -> (Event, Revision) {
        let wait = Duration::from_secs(5);
        (
            self.events.recv_timeout(wait).unwrap(),
            self.revisions.recv_timeout(wait).unwrap(),
        )
    }
}

fn focus(cx: &mut VisualTestContext) -> gpui_kit::FocusHandle {
    let at = cx.debug_bounds("initial").unwrap().center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.focused(cx).unwrap())
}

// The same quad encodes the shared publication in its color and the
// window-local keyboard count in its width. Read the last painted scene.
fn check(
    cx: &mut VisualTestContext,
    app: &Entity<MoonframeApp>,
    revision: &Revision,
    hits: i64,
    color: [u8; 3],
) -> (usize, usize) {
    let bounds = cx.debug_bounds("reader").unwrap();
    cx.update(|window, cx| {
        let app = app.read(cx);
        assert_eq!(window.window_handle().window_id(), app.main_window_id());
        let ws = &app.workspace;
        let slot = ws.slot(SHELL).unwrap();
        assert_eq!(ws.host_revision("feed"), Some(revision.stamp()));
        assert_eq!(slot.drawn_input("feed"), Some(revision.input()));
        assert_eq!(
            slot.state().unwrap().unwrap().get("hits"),
            Some(&Data::Integer(hits))
        );
        let viewport = Bounds::new(Default::default(), window.viewport_size());
        let mut markers = Vec::new();
        for quad in window.painted_quads() {
            let Some(solid) = quad.background.as_solid() else {
                continue;
            };
            let rect = quad.bounds.map(|v| px(v.0 / window.scale_factor()));
            if rect.size.width == px(80. + 10. * hits as f32) && rect.size.height == px(40.) {
                assert!(bounds.contains(&rect.center()));
                assert!(viewport.contains(&rect.center()));
                assert_eq!(solid.a, 1.);
                let rgb = solid.to_rgb();
                markers.push([rgb.r, rgb.g, rgb.b].map(|c| (c * 255.).round() as u8));
            }
        }
        assert_eq!(markers, [color]);
        (ws.views_run(), app.views.layers().frames())
    })
}

#[gpui_kit::test]
fn two_windows_reject_a_retired_workers_wake(cx: &mut TestAppContext) {
    let mut first = open(cx, PAGE);
    first.app.update(first.cx, |app, _| {
        assert!(app.workspace.trace_view(SHELL, true))
    });
    let old = Feed::start("initial");
    let (start, initial) = old.next();
    drain(&mut first, start);
    check(first.cx, &first.app, &initial, 0, [255, 255, 0]);

    // Join after publication. The first traced key update must read the
    // cached input without another wake from the provider.
    first.cx.update(|_, cx| open_main_window(cx));
    first.cx.run_until_parked();
    let (handle, other) = first.cx.update(|_, cx| {
        let other = main_windows(cx)
            .into_iter()
            .find(|app| *app != first.app)
            .unwrap();
        let id = other.read(cx).main_window_id();
        assert_ne!(id, first.app.read(cx).main_window_id());
        (
            cx.windows()
                .into_iter()
                .find(|w| w.window_id() == id)
                .unwrap(),
            other,
        )
    });
    let mut second = VisualTestContext::from_window(handle, first.cx);
    other.update(&mut second, |app, _| {
        assert!(app.workspace.trace_view(SHELL, true))
    });
    let first_focus = focus(first.cx);
    let second_focus = focus(&mut second);
    assert_ne!(first_focus, second_focus);
    second.simulate_keystrokes("enter");
    second.run_until_parked();
    check(first.cx, &first.app, &initial, 0, [255, 255, 0]);
    check(&mut second, &other, &initial, 1, [255, 255, 0]);

    old.job.trigger().update(|value| *value = "stale");
    let (held, stale) = old.next();
    assert_eq!(stale.input().worker, initial.input().worker);
    assert!(!stale.cancelled());
    drop(old);
    assert!(stale.cancelled());

    let new = Feed::start("restart");
    let (start, restarted) = new.next();
    drain(&mut first, start);
    check(first.cx, &first.app, &restarted, 0, [0, 0, 255]);
    check(&mut second, &other, &restarted, 1, [0, 0, 255]);
    new.job.trigger().update(|value| *value = "winner");
    let (wake, winner) = new.next();
    assert_eq!(winner.stamp(), ProviderRevision {
        request: 2,
        generation: 2
    });
    assert_eq!(stale.stamp(), winner.stamp());
    assert_ne!(
        stale.input().worker.unwrap(),
        winner.input().worker.unwrap()
    );
    assert_eq!(restarted.input().worker, winner.input().worker);
    drain(&mut first, wake);
    assert!(winner.accepted());
    let both = |first: &mut Window<'_>, second: &mut VisualTestContext| {
        [
            check(first.cx, &first.app, &winner, 0, [0, 255, 0]),
            check(second, &other, &winner, 1, [0, 255, 0]),
        ]
    };
    let before = both(&mut first, &mut second);
    drain(&mut first, held);
    assert!(!stale.accepted());
    assert_eq!(both(&mut first, &mut second), before);
    assert!(first.cx.update(|window, _| first_focus.is_focused(window)));
    assert!(second.update(|window, _| second_focus.is_focused(window)));
    first.cx.simulate_keystrokes("enter enter");
    first.cx.run_until_parked();
    check(first.cx, &first.app, &winner, 2, [0, 255, 0]);
    check(&mut second, &other, &winner, 1, [0, 255, 0]);
}
