//! Compare the pinned stock gpui-base component independently from the Div fixture.
use gpui::{
    Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, TestAppContext,
    VisualTestContext, Window, div, point, prelude::*, px,
};
use gpui_base::{Button, Root};

struct Controls {
    handles: Vec<FocusHandle>,
    disabled: bool,
    clicks: Vec<&'static str>,
}
impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().tab_group().children(
            ["Before", "Target", "After"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    Button::new(name)
                        .track_focus(&self.handles[i])
                        .tab_index(i as isize)
                        .disabled(i == 1 && self.disabled)
                        .accessibility_label(name)
                        .w(px(180.))
                        .h(px(40.))
                        .child(name)
                        .on_click(cx.listener(move |view, _, _, _| view.clicks.push(name)))
                })
                .collect::<Vec<_>>(),
        )
    }
}
struct Kit<'a> {
    controls: Entity<Controls>,
    cx: &'a mut VisualTestContext,
}
impl<'a> Kit<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        cx.update(gpui_base::init);
        let controls = cx.new(|cx| Controls {
            handles: (0..3).map(|_| cx.focus_handle()).collect(),
            disabled: false,
            clicks: vec![],
        });
        let (_, cx) = cx.add_window_view(|w, cx| Root::new(controls.clone(), w, cx));
        cx.simulate_accessibility_activation();
        cx.update(|w, cx| {
            w.activate_window();
            w.draw(cx).clear(cx);
            controls.read(cx).handles[0].clone().focus(w, cx);
            w.draw(cx).clear(cx);
        });
        let mut kit = Self { controls, cx };
        kit.key("tab");
        kit.check(1, &[]);
        kit
    }

    fn disabled(&mut self, value: bool) {
        self.cx.update(|w, cx| {
            self.controls.update(cx, |v, cx| {
                v.disabled = value;
                cx.notify();
            });
            w.draw(cx).clear(cx);
        });
    }
    fn check(&mut self, index: usize, expected: &[&str]) {
        self.cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            self.controls.update(cx, |v, _| {
                let focused = v.handles.iter().position(|h| h.is_focused(w));
                let clicks = std::mem::take(&mut v.clicks);
                println!(
                    "disabled={} focus={focused:?} clicks={clicks:?}",
                    v.disabled
                );
                assert_eq!((focused, clicks.as_slice()), (Some(index), expected));
            });
        });
    }
    fn press(&mut self, key: &'static str, down: bool) {
        let keystroke = self
            .cx
            .update(|_, cx| Keystroke::parse_with_os(key, cx.platform_info().os).unwrap());
        if down {
            self.cx.simulate_event(KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            });
        } else {
            self.cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
    fn key(&mut self, key: &'static str) {
        self.press(key, true);
        self.press(key, false);
    }
    fn pointer(&mut self, down: bool) {
        let point = point(px(80.), px(60.));
        if down {
            self.cx
                .simulate_mouse_down(point, MouseButton::Left, Default::default());
        } else {
            self.cx
                .simulate_mouse_up(point, MouseButton::Left, Default::default());
        }
    }
}
fn traversal(cx: &mut TestAppContext, forward: bool) {
    let mut t = Kit::new(cx);
    t.key("space");
    t.check(1, &["Target"]);
    t.disabled(true);
    t.check(1, &[]);
    t.key("space");
    t.key("enter");
    t.pointer(true);
    t.pointer(false);
    t.check(1, &[]);
    let (key, back, index) = if forward {
        ("tab", "shift-tab", 2)
    } else {
        ("shift-tab", "tab", 0)
    };
    t.key(key);
    t.check(index, &[]);
    t.key(back);
    t.check(2 - index, &[]);
    t.disabled(false);
    t.key(key);
    t.check(1, &[]);
    t.pointer(true);
    t.pointer(false);
    t.check(1, &["Target"]);
}
#[gpui::test]
fn kit_next(cx: &mut TestAppContext) {
    traversal(cx, true)
}
#[gpui::test]
fn kit_previous(cx: &mut TestAppContext) {
    traversal(cx, false)
}

fn interrupted(cx: &mut TestAppContext, pointer: bool) {
    let mut t = Kit::new(cx);
    if pointer {
        t.pointer(true);
    } else {
        t.press("space", true);
    }
    t.check(1, &[]);
    t.disabled(true);
    t.check(1, &[]);
    t.disabled(false);
    t.check(1, &[]);
    if pointer {
        t.pointer(false);
    } else {
        t.press("space", false);
    }
    t.check(1, &[]);
    t.key("space");
    t.check(1, &["Target"]);
}

#[gpui::test]
fn kit_key_interrupted(cx: &mut TestAppContext) {
    interrupted(cx, false)
}
#[gpui::test]
fn kit_mouse_interrupted(cx: &mut TestAppContext) {
    interrupted(cx, true)
}
