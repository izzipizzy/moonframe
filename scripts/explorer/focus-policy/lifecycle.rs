use gpui::{
    Context, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, TestAppContext, Window,
    div, point, prelude::*, px,
};

struct Control {
    focus: FocusHandle,
    listening: bool,
    clicks: usize,
}

impl Render for Control {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("control")
            .size_full()
            .track_focus(&self.focus)
            .when(self.listening, |button| {
                button.on_click(cx.listener(|state, _, _, _| state.clicks += 1))
            })
    }
}

fn interrupt(cx: &mut TestAppContext, pointer: bool) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Control {
            focus,
            listening: true,
            clicks: 0,
        }
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let keystroke =
        cx.update(|_, cx| Keystroke::parse_with_os("space", cx.platform_info().os).unwrap());
    let p = point(px(20.), px(20.));
    for interrupted in [false, true, false] {
        if pointer {
            cx.simulate_mouse_down(p, MouseButton::Left, Default::default());
        } else {
            cx.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
        }
        for listening in [!interrupted, true] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.listening = listening;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            });
        }
        if pointer {
            cx.simulate_mouse_up(p, MouseButton::Left, Default::default());
        } else {
            cx.simulate_event(KeyUpEvent {
                keystroke: keystroke.clone(),
            });
        }
        cx.update(|w, cx| {
            view.update(cx, |v, _| {
                assert!(v.focus.is_focused(w));
                assert_eq!(std::mem::take(&mut v.clicks), usize::from(!interrupted));
            });
        });
    }
}

#[gpui::test]
fn removing_click_listener_cancels_pending_key_press(cx: &mut TestAppContext) {
    interrupt(cx, false);
}

#[gpui::test]
fn removing_click_listener_cancels_pending_mouse_press(cx: &mut TestAppContext) {
    interrupt(cx, true);
}
