//! Installed only in the disposable inbox test tree.
use {
    crate::e2e::{Window as TestWindow, inbox::Scenes},
    gpui_kit::{
        AnyElement, App, AppContext as _, Bounds, Element, ElementId, GlobalElementId,
        InspectorElementId, LayoutId, Pixels, Window,
    },
    std::{cell::RefCell, rc::Rc, time::Instant},
};

#[derive(Default)]
pub(super) struct Phases {
    request: f64,
    gap: f64,
    prepaint: f64,
    paint: f64,
    paints: usize,
}

pub(super) struct Probe(pub(super) AnyElement, pub(super) Rc<RefCell<Scenes>>);

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}

impl Element for Probe {
    type PrepaintState = ();
    type RequestLayoutState = Instant;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Instant) {
        let start = Instant::now();
        let id = self.0.request_layout(window, cx);
        let elapsed = ms(start);
        self.1.borrow_mut().phases.request += elapsed;
        (id, Instant::now())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        end: &mut Instant,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.1.borrow_mut().phases.gap += ms(*end);
        let start = Instant::now();
        self.0.prepaint(window, cx);
        let elapsed = ms(start);
        self.1.borrow_mut().phases.prepaint += elapsed;
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Instant,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let start = Instant::now();
        self.0.paint(window, cx);
        let elapsed = ms(start);
        let phases = &mut self.1.borrow_mut().phases;
        phases.paint += elapsed;
        phases.paints += 1;
    }
}

pub(super) fn measure(
    window: &mut TestWindow<'_>,
    scenes: &RefCell<Scenes>,
    case: &str,
    run: impl FnOnce(&mut TestWindow<'_>),
) {
    let views = |w: &TestWindow<'_>| w.cx.read_entity(&w.app, |app, _| app.workspace.views_run());
    let before = views(window);
    let frame = scenes.borrow().frame;
    scenes.borrow_mut().phases = Phases::default();
    let start = Instant::now();
    run(window);
    let total = ms(start);
    let views = views(window) - before;
    let scenes = scenes.borrow();
    let Phases {
        request,
        gap,
        prepaint,
        paint,
        paints,
    } = scenes.phases;
    assert_eq!(scenes.frame - frame, paints);
    assert_eq!(paints, usize::from(case != "stale"));
    if matches!(case, "refresh" | "stale") {
        assert_eq!(views, 0);
    }
    let avatars = scenes.painted.len();
    eprintln!(
        "frame_work {case},{total},{request},{gap},{prepaint},{paint},{paints},{views},{avatars}"
    );
}
