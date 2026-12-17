//! Keep an ongoing drag eligible when only the click handler disappears.
use gpui::{Context, MouseButton, TestAppContext, Window, div, point, prelude::*, px};
struct DragPreview;
impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(8.))
    }
}
struct Row {
    listen: bool,
    clicks: usize,
}
impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("row")
            .size_full()
            .on_drag("item", |_, _, _, cx| cx.new(|_| DragPreview))
            .when(self.listen, |row| {
                row.on_click(cx.listener(|row, _, _, _| row.clicks += 1))
            })
    }
}

#[gpui::test]
fn live_drag_survives_click_removal(cx: &mut TestAppContext) {
    let (row, cx) = cx.add_window_view(|_, _| Row {
        listen: true,
        clicks: 0,
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let start = point(px(30.), px(40.));
    let end = point(px(90.), px(40.));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.update(|w, cx| {
        row.update(cx, |v, cx| {
            v.listen = false;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert!(!cx.has_active_drag());
    });
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.update(|_, cx| assert!(cx.has_active_drag()));
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.update(|_, cx| {
        assert!(!cx.has_active_drag());
        assert_eq!(row.read(cx).clicks, 0);
    });
}
