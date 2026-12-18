use gpui::{
    Context, HitboxId, IntoElement, MouseButton, Render, Role, TestAppContext, Window,
    accesskit::{Action, ActionRequest, TreeId},
    canvas, div, point,
    prelude::*,
    px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default, Clone)]
struct Capture {
    active: Rc<Cell<Option<HitboxId>>>,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Render for Capture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let active = self.active.clone();
        let down = self.log.clone();
        let up = self.log.clone();
        let click = self.log.clone();
        div()
            .flex()
            .flex_row()
            .child(
                div()
                    .id("activate")
                    .role(Role::Button)
                    .aria_label("Activate")
                    .size(px(60.))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        down.borrow_mut().push("down")
                    })
                    .on_mouse_up(MouseButton::Left, move |_, _, _| up.borrow_mut().push("up"))
                    .on_click(move |_, _, _| click.borrow_mut().push("click")),
            )
            .child(
                canvas(
                    move |bounds, window, _| {
                        active.set(Some(window.insert_hitbox(bounds, Default::default()).id));
                    },
                    |_, _, _, _| {},
                )
                .size(px(40.)),
            )
    }
}

#[gpui::test]
fn activation_preserves_capture_and_skips_pointer_phases(cx: &mut TestAppContext) {
    let record = Capture::default();
    let (_, cx) = cx.add_window_view(|_, _| record.clone());
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let id = record.active.get().unwrap();
    let retained = cx.update(|window, cx| {
        let tree = window.a11y.debug.last_tree_update.clone().unwrap();
        let target_node = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Activate"))
            .unwrap()
            .0;
        window.capture_pointer(id);
        window.handle_a11y_action(
            ActionRequest {
                action: Action::Click,
                target_node,
                target_tree: TreeId::ROOT,
                data: None,
            },
            cx,
        );
        let retained = window.captured_hitbox() == Some(id);
        window.release_pointer();
        retained
    });
    cx.run_until_parked();
    let activated = record.log.take();
    cx.simulate_click(point(px(20.), px(20.)), Default::default());
    assert_eq!(
        (retained, activated, record.log.take()),
        (true, vec!["click"], vec!["down", "click", "up"])
    );
}
