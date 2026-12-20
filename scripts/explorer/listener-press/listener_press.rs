use gpui::{
    App, Bounds, Context, Div, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Render, Stateful, TestAppContext, VisualTestContext, Window,
    accesskit::{Action, ActionRequest, NodeId, Role, TreeId, TreeUpdate},
    div, point,
    prelude::*,
    px,
};
use std::{cell::RefCell, rc::Rc};

// Keep the real listeners installed as the control becomes disabled.
struct Control {
    inner: Stateful<Div>,
    disabled: bool,
}

impl Element for Control {
    type RequestLayoutState = <Stateful<Div> as Element>::RequestLayoutState;
    type PrepaintState = <Stateful<Div> as Element>::PrepaintState;
    fn id(&self) -> Option<ElementId> {
        Element::id(&self.inner)
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.inner.source_location()
    }
    fn a11y_role(&self) -> Option<Role> {
        self.inner.a11y_role()
    }
    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        self.inner.write_a11y_info(node);
        if self.disabled {
            node.set_disabled();
        }
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.inner.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.inner
            .prepaint(id, inspector, bounds, layout, window, cx)
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .paint(id, inspector, bounds, layout, state, window, cx)
    }
}

type Log = Rc<RefCell<Vec<&'static str>>>;

struct Fixture {
    role: Role,
    offset: f32,
    disabled: bool,
    explicit: bool,
    pointer: bool,
    removed: bool,
    replacement: bool,
    log: Log,
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let click = self.log.clone();
        let fallback = self.log.clone();
        let adjacent = self.log.clone();
        let focus = self.log.clone();
        let target = div()
            .id(if self.replacement {
                "next"
            } else {
                "target"
            })
            .role(self.role)
            .aria_label("Target")
            .w(px(96.))
            .h(px(32.))
            .flex_shrink_0()
            .when(self.pointer, |d| {
                d.on_click(move |_, _, _| fallback.borrow_mut().push("pointer"))
            })
            .on_a11y_action(Action::Focus, move |_, _, _| {
                focus.borrow_mut().push("focus")
            })
            .when(self.explicit, |d| {
                d.on_a11y_action(Action::Click, move |_, _, _| {
                    click.borrow_mut().push("explicit")
                })
            });
        div()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(96.))
                    .h(px(32.))
                    .overflow_hidden()
                    .flex_shrink_0()
                    .child(div().w(px(96.)).h(px(32.)).ml(px(self.offset)).when(
                        !self.removed,
                        |d| {
                            d.child(Control {
                                inner: target,
                                disabled: self.disabled,
                            })
                        },
                    )),
            )
            .child(
                div()
                    .id("neighbor")
                    .role(Role::Button)
                    .aria_label("Neighbor")
                    .w(px(180.))
                    .h(px(32.))
                    .on_click(move |_, _, _| adjacent.borrow_mut().push("neighbor")),
            )
    }
}

fn tree(cx: &mut VisualTestContext) -> TreeUpdate {
    cx.update(|window, _| window.a11y.debug.last_tree_update.clone().unwrap())
}

fn request(cx: &mut VisualTestContext, target_node: NodeId, action: Action) {
    cx.update(|window, cx| {
        window.handle_a11y_action(
            ActionRequest {
                target_tree: TreeId::ROOT,
                target_node,
                action,
                data: None,
            },
            cx,
        )
    });
    cx.run_until_parked();
}

fn target(cx: &mut VisualTestContext) -> NodeId {
    tree(cx)
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Target"))
        .unwrap()
        .0
}

fn open(
    cx: &mut TestAppContext,
    role: Role,
    explicit: bool,
) -> (gpui::Entity<Fixture>, Log, &mut VisualTestContext) {
    let log = Log::default();
    let (view, cx) = cx.add_window_view(|_, _| Fixture {
        role,
        explicit,
        log: log.clone(),
        disabled: false,
        pointer: true,
        removed: false,
        replacement: false,
        offset: 0.,
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (view, log, cx)
}

fn update(
    view: &gpui::Entity<Fixture>,
    cx: &mut VisualTestContext,
    edit: impl FnOnce(&mut Fixture),
) {
    view.update(cx, |this, cx| {
        edit(this);
        cx.notify();
    });
    cx.run_until_parked();
}

fn clipped(cx: &mut TestAppContext, role: Role, explicit: bool) {
    let (view, log, cx) = open(cx, role, explicit);
    let id = target(cx);
    let expected = if explicit {
        "explicit"
    } else {
        "pointer"
    };
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let mut frames = Vec::new();
    for offset in [0., 80., 104., 0.] {
        update(&view, cx, |f| f.offset = offset);
        assert_eq!(target(cx), id);
        request(cx, id, Action::Click);
        let rect = tree(cx)
            .nodes
            .into_iter()
            .find(|(key, _)| *key == id)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        frames.push((rect.width() / scale, log.take()));
    }
    assert_eq!(
        frames,
        [
            (96., vec![expected]),
            (16., vec![expected]),
            (0., vec![]),
            (96., vec![expected]),
        ]
    );
}

#[gpui::test]
fn button_listener(cx: &mut TestAppContext) {
    clipped(cx, Role::Button, true);
}

#[gpui::test]
fn link_listener(cx: &mut TestAppContext) {
    clipped(cx, Role::Link, true);
}

#[gpui::test]
fn link_fallback(cx: &mut TestAppContext) {
    clipped(cx, Role::Link, false);
}

fn disabled(cx: &mut TestAppContext, role: Role) {
    let (view, log, cx) = open(cx, role, true);
    let id = target(cx);
    for state in [false, true, false] {
        update(&view, cx, |f| f.disabled = state);
        assert_eq!(target(cx), id);
        let node = tree(cx)
            .nodes
            .into_iter()
            .find(|(key, _)| *key == id)
            .unwrap()
            .1;
        assert_eq!(node.is_disabled(), state);
        request(cx, id, Action::Click);
        assert_eq!(
            log.take(),
            if state {
                vec![]
            } else {
                vec!["explicit"]
            }
        );
    }
}

#[gpui::test]
fn disabled_button(cx: &mut TestAppContext) {
    disabled(cx, Role::Button);
}

#[gpui::test]
fn disabled_link(cx: &mut TestAppContext) {
    disabled(cx, Role::Link);
}

#[gpui::test]
fn missing_bounds(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Link, true);
    let id = target(cx);
    update(&view, cx, |f| f.removed = true);
    assert!(tree(cx).nodes.iter().all(|(key, _)| *key != id));
    request(cx, id, Action::Click);
    assert!(log.take().is_empty());
    let orphan = log.clone();
    cx.update(|window, _| {
        window.on_a11y_action(id, Action::Click, move |_, _, _| {
            orphan.borrow_mut().push("orphan")
        })
    });
    request(cx, id, Action::Click);
    assert_eq!(log.take(), Vec::<&str>::new());
}

#[gpui::test]
fn hidden_link_retains_focus_action(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Link, true);
    let id = target(cx);
    update(&view, cx, |f| f.offset = 104.);
    assert_eq!(target(cx), id);
    request(cx, id, Action::Focus);
    assert_eq!(log.take(), ["focus"]);
    request(cx, id, Action::Click);
    assert_eq!(log.take(), Vec::<&str>::new());
    cx.simulate_click(point(px(152.), px(16.)), Default::default());
    assert_eq!(log.take(), ["neighbor"]);
}

#[gpui::test]
fn button_fallback(cx: &mut TestAppContext) {
    clipped(cx, Role::Button, false);
}

#[gpui::test]
fn withdrawn_click_does_not_fall_through(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Link, true);
    let id = target(cx);
    update(&view, cx, |f| f.pointer = false);
    request(cx, id, Action::Click);
    assert_eq!(log.take(), ["explicit"]);
    update(&view, cx, |f| {
        f.explicit = false;
        f.offset = 104.;
    });
    assert_eq!(target(cx), id);
    request(cx, id, Action::Click);
    assert_eq!(log.take(), Vec::<&str>::new());
}

#[gpui::test]
fn moved_to_neighbor(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Button, true);
    let id = target(cx);
    update(&view, cx, |f| f.offset = 104.);
    request(cx, id, Action::Click);
    assert_eq!(log.take(), Vec::<&str>::new());
    cx.simulate_click(point(px(152.), px(16.)), Default::default());
    assert_eq!(log.take(), ["neighbor"]);
}

#[gpui::test]
fn stale_id_at_reused_position(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Button, true);
    let old = target(cx);
    update(&view, cx, |f| f.replacement = true);
    let new = target(cx);
    assert_ne!(old, new);
    request(cx, old, Action::Click);
    assert!(log.take().is_empty());
    request(cx, new, Action::Click);
    assert_eq!(log.take(), ["explicit"]);
}

#[gpui::test]
fn stale_listener_without_advertised_click(cx: &mut TestAppContext) {
    let (view, log, cx) = open(cx, Role::Link, true);
    let id = target(cx);
    update(&view, cx, |f| {
        f.explicit = false;
        f.pointer = false;
    });
    let node = tree(cx)
        .nodes
        .into_iter()
        .find(|(key, _)| *key == id)
        .unwrap()
        .1;
    assert!(!node.supports_action(Action::Click));
    assert!(node.bounds().unwrap().width() > 0.);
    let stale = log.clone();
    cx.update(|window, _| {
        window.on_a11y_action(id, Action::Click, move |_, _, _| {
            stale.borrow_mut().push("stale")
        })
    });
    request(cx, id, Action::Click);
    assert_eq!(log.take(), Vec::<&str>::new());
}
