use gpui::{
    Context, IntoElement, Render, Role, Window, accesskit::Action, div, prelude::*, px, rgb,
};
use std::rc::Rc;

pub(crate) type Sink = Rc<dyn Fn(&'static str)>;

pub(crate) struct Layers {
    pub(crate) send: Sink,
}

fn layer(
    send: &Sink,
    name: &'static str,
    cover: &'static str,
    blocked: bool,
    explicit: bool,
) -> impl IntoElement {
    let base = send.clone();
    let overlay = send.clone();
    let custom = send.clone();
    div()
        .relative()
        .w(px(240.))
        .h(px(44.))
        .flex_shrink_0()
        .child(
            div()
                .id(name)
                .role(Role::Button)
                .aria_label(name)
                .size_full()
                .bg(rgb(0x337799))
                .on_click(move |_, _, _| base(name))
                .when(explicit, |d| {
                    d.on_a11y_action(Action::Click, move |_, _, _| custom("Explicit"))
                }),
        )
        .child(
            div()
                .id(cover)
                .role(Role::Button)
                .aria_label(cover)
                .absolute()
                .left(px(80.))
                .top_0()
                .w(px(80.))
                .h(px(44.))
                .bg(rgb(0x996633))
                .when(blocked, |d| d.occlude())
                .on_click(move |_, _, cx| {
                    overlay(cover);
                    cx.stop_propagation();
                }),
        )
}

impl Render for Layers {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let outer = self.send.clone();
        let inner = self.send.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(px(96.))
            .pl(px(48.))
            .gap(px(12.))
            .child(layer(&self.send, "Back", "Front", true, false))
            .child(layer(&self.send, "Custom", "Shield", true, true))
            .child(layer(&self.send, "Shared", "Glass", false, false))
            .child(
                div()
                    .id("Parent")
                    .role(Role::Button)
                    .aria_label("Parent")
                    .relative()
                    .w(px(240.))
                    .h(px(44.))
                    .bg(rgb(0x335577))
                    .on_click(move |_, _, _| outer("Parent"))
                    .child(
                        div()
                            .id("Child")
                            .role(Role::Button)
                            .aria_label("Child")
                            .absolute()
                            .left(px(80.))
                            .top_0()
                            .w(px(80.))
                            .h(px(44.))
                            .bg(rgb(0x997733))
                            .on_click(move |_, _, _| inner("Child")),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        TestAppContext, VisualTestContext,
        accesskit::{Action, ActionRequest, TreeId},
        point, px,
    };
    use std::{cell::RefCell, rc::Rc};
    type Receipts = Rc<RefCell<Vec<&'static str>>>;

    fn setup(cx: &mut TestAppContext) -> (Receipts, &mut VisualTestContext) {
        let log = Receipts::default();
        let record = log.clone();
        let (_, cx) = cx.add_window_view(|_, _| crate::window::a11y::debug::overlap::Layers {
            send: Rc::new(move |name| record.borrow_mut().push(name)),
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        (log, cx)
    }

    fn press(cx: &mut VisualTestContext, name: &str) {
        cx.update(|window, cx| {
            let tree = window.a11y.debug.last_tree_update.clone().unwrap();
            let target_node = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(name))
                .unwrap()
                .0;
            window.handle_a11y_action(
                ActionRequest {
                    action: Action::Click,
                    target_node,
                    target_tree: TreeId::ROOT,
                    data: None,
                },
                cx,
            );
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn blocked_center_cannot_redirect(cx: &mut TestAppContext) {
        let (log, cx) = setup(cx);
        press(cx, "Back");
        assert_eq!(log.take(), Vec::<&str>::new());
        press(cx, "Front");
        assert_eq!(log.take(), ["Front"]);
    }

    #[gpui::test]
    fn explicit_listener_wins(cx: &mut TestAppContext) {
        let (log, cx) = setup(cx);
        press(cx, "Custom");
        assert_eq!(log.take(), ["Explicit"]);
    }

    #[gpui::test]
    fn shared_hit_does_not_activate_sibling(cx: &mut TestAppContext) {
        let (log, cx) = setup(cx);
        press(cx, "Shared");
        assert_eq!(log.take(), ["Shared"]);
    }

    #[gpui::test]
    fn nested_click_is_targeted(cx: &mut TestAppContext) {
        let (log, cx) = setup(cx);
        press(cx, "Child");
        let child = log.take();
        press(cx, "Parent");
        assert_eq!((child, log.take()), (vec!["Child"], vec!["Parent"]));
    }

    #[gpui::test]
    fn real_pointer_still_obeys_layers(cx: &mut TestAppContext) {
        let (log, cx) = setup(cx);
        for (x, expected) in [(168., "Front"), (72., "Back")] {
            cx.simulate_click(point(px(x), px(118.)), Default::default());
            assert_eq!(log.take(), [expected]);
        }
    }
}
