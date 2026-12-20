//! A stable element id re-renders with new callbacks between the two input edges.
use gpui::{
    Context, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, TestAppContext, Window,
    div, point, prelude::*, px,
};
use std::{cell::RefCell, rc::Rc};

struct Preview;
impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size(px(8.))
    }
}

struct Payload(&'static str);

struct Surface {
    bindings: &'static str,
    owner: &'static str,
    focus: FocusHandle,
    log: Rc<RefCell<Vec<String>>>,
}

impl Render for Surface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = self.owner;
        let log = self.log.clone();
        let source = div()
            .id("source")
            .size(px(160.))
            .track_focus(&self.focus)
            .when(self.bindings.contains('C'), |d| {
                d.on_click(cx.listener(move |view, _, _, _| {
                    view.log.borrow_mut().push(format!("click-{owner}"));
                }))
            })
            .when(self.bindings.contains('A'), |d| {
                d.on_aux_click(cx.listener(move |view, _, _, _| {
                    view.log.borrow_mut().push(format!("aux-{owner}"));
                }))
            })
            .when(self.bindings.contains('D'), |d| {
                d.on_drag(Payload(owner), move |payload, _, _, cx| {
                    log.borrow_mut().push(format!("drag-{}", payload.0));
                    cx.new(|_| Preview)
                })
            });
        div().size_full().flex().child(source).child(
            div().id("destination").size(px(160.)).on_drop(cx.listener(
                |view, payload: &Payload, _, _| {
                    view.log.borrow_mut().push(format!("drop-{}", payload.0));
                },
            )),
        )
    }
}

fn run(
    cx: &mut TestAppContext,
    name: &str,
    input: &str,
    down: &'static str,
    middle: &'static str,
    up: &'static str,
    expected: &str,
) {
    let log = Rc::new(RefCell::new(vec![]));
    let (view, cx) = cx.add_window_view(|w, cx| {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        Surface {
            bindings: down,
            owner: "old",
            focus,
            log: log.clone(),
        }
    });
    let draw =
        |context: &mut gpui::VisualTestContext, bindings: &'static str, owner: &'static str| {
            context.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.bindings = bindings;
                    v.owner = owner;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
                assert!(view.read(cx).focus.is_focused(w));
            });
        };
    let key = |s: &'static str| Keystroke::parse(s).unwrap();
    let start = point(px(30.), px(30.));
    let moved = point(px(90.), px(30.));
    let end = point(px(220.), px(30.));
    let left = MouseButton::Left;
    let button = match input {
        "right" | "cross_mouse" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        _ => left,
    };
    let is_key = matches!(input, "space" | "enter" | "cross_key" | "repeat");
    let key_name = if input == "enter" {
        "enter"
    } else {
        "space"
    };
    draw(cx, down, "old");
    if is_key {
        cx.simulate_event(KeyDownEvent {
            keystroke: key(key_name),
            is_held: false,
            prefer_character_input: false,
        });
    } else {
        cx.simulate_mouse_down(start, button, Default::default());
    }
    if input == "active" {
        cx.simulate_mouse_move(moved, left, Default::default());
        cx.update(|_, cx| assert!(cx.has_active_drag()));
    }
    draw(cx, middle, "middle");
    draw(
        cx,
        up,
        if name.ends_with("_redraw") {
            "old"
        } else {
            "new"
        },
    );
    if input == "active" {
        cx.update(|_, cx| assert!(cx.has_active_drag()));
    }
    if is_key {
        if input == "repeat" {
            cx.simulate_event(KeyDownEvent {
                keystroke: key(key_name),
                is_held: true,
                prefer_character_input: false,
            });
        }
        cx.simulate_event(KeyUpEvent {
            keystroke: key(if input == "cross_key" {
                "enter"
            } else {
                key_name
            }),
        });
    } else {
        let pos = if matches!(input, "drag" | "active") {
            cx.simulate_mouse_move(moved, left, Default::default());
            cx.simulate_mouse_move(end, left, Default::default());
            end
        } else {
            start
        };
        if input == "cross_mouse" {
            cx.simulate_mouse_up(pos, left, Default::default());
            log.borrow_mut().push("matching-up".into());
        }
        cx.simulate_mouse_up(pos, button, Default::default());
    }
    cx.update(|w, cx| {
        assert!(!cx.has_active_drag());
        assert!(view.read(cx).focus.is_focused(w));
    });
    let observed = log.take().join("+");
    let observed = if observed.is_empty() {
        "none"
    } else {
        &observed
    };
    draw(cx, "C", "fresh");
    cx.simulate_click(start, Default::default());
    assert_eq!(log.take(), ["click-fresh"]);
    println!("BIND {name} {input} {down} {middle} {up} {expected} {observed}");
    assert_eq!(observed, expected);
}

// C = primary click, A = auxiliary click, D = drag. A dash means no binding.
macro_rules! case {
    ($name:ident,$input:literal,$down:literal,$middle:literal,$up:literal,$expected:literal) => {
        #[gpui::test]
        fn $name(cx: &mut TestAppContext) {
            run(
                cx,
                stringify!($name),
                $input,
                $down,
                $middle,
                $up,
                $expected,
            );
        }
    };
}

case!(primary_redraw, "left", "C", "C", "C", "click-old");
case!(space_redraw, "space", "C", "C", "C", "click-old");
case!(aux_redraw, "middle", "A", "A", "A", "aux-old");
case!(drag_redraw, "drag", "D", "D", "D", "drag-old+drop-old");
case!(primary_replace, "left", "C", "C", "C", "click-new");
case!(keyboard_replace, "enter", "C", "C", "C", "click-new");
case!(aux_replace, "right", "A", "A", "A", "aux-new");
case!(drag_replace, "drag", "D", "D", "D", "drag-new+drop-new");
case!(primary_removed, "left", "C", "-", "C", "none");
case!(keyboard_removed, "space", "C", "-", "C", "none");
case!(aux_removed, "middle", "A", "-", "A", "none");
case!(drag_removed, "drag", "D", "-", "D", "none");
case!(primary_gap_drag, "left", "CD", "D", "CD", "none");
case!(primary_gap_aux, "left", "CA", "A", "CA", "none");
case!(keyboard_gap_drag, "space", "CD", "D", "CD", "none");
case!(keyboard_gap_aux, "enter", "CA", "A", "CA", "none");
case!(aux_gap_click, "right", "CA", "C", "CA", "none");
case!(aux_gap_drag, "middle", "AD", "D", "AD", "none");
case!(drag_gap_click, "drag", "CD", "C", "CD", "none");
case!(drag_gap_aux, "drag", "AD", "A", "AD", "none");
case!(drag_to_click, "left", "D", "C", "C", "none");
case!(aux_to_click, "left", "A", "C", "C", "none");
case!(keyboard_from_aux, "space", "A", "C", "C", "none");
case!(keyboard_from_drag, "enter", "D", "C", "C", "none");
case!(click_to_drag, "drag", "C", "D", "D", "none");
case!(aux_to_drag, "drag", "A", "D", "D", "none");
case!(click_to_aux, "right", "C", "A", "A", "none");
case!(primary_kept, "left", "CAD", "C", "CAD", "click-new");
case!(keyboard_kept, "enter", "CAD", "C", "CAD", "click-new");
case!(aux_kept, "middle", "CAD", "A", "CAD", "aux-new");
case!(drag_kept, "drag", "CAD", "D", "CAD", "drag-new+drop-new");
case!(
    active_removed,
    "active",
    "CD",
    "-",
    "C",
    "drag-old+drop-old"
);
case!(
    active_replaced,
    "active",
    "D",
    "D",
    "D",
    "drag-old+drop-old"
);
case!(
    active_mixed,
    "active",
    "CAD",
    "A",
    "CD",
    "drag-old+drop-old"
);
case!(
    mismatched_mouse,
    "cross_mouse",
    "CA",
    "CA",
    "CA",
    "matching-up+aux-new"
);
case!(mismatched_key, "cross_key", "C", "C", "C", "none");
case!(repeat_after_gap, "repeat", "C", "-", "C", "none");
case!(repeat_kept, "repeat", "C", "C", "C", "click-new");
