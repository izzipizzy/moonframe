use crate::{Form, NAMES};
use gpui::{
    Entity, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext,
    accesskit::{Action, ActionRequest, TreeId},
    point, px,
};
use std::{cell::RefCell, rc::Rc};

struct Trial<'a> {
    cx: &'a mut VisualTestContext,
    form: Entity<Form>,
    log: Rc<RefCell<Vec<String>>>,
}
impl<'a> Trial<'a> {
    fn new(cx: &'a mut TestAppContext, guarded: bool) -> Self {
        let log = Rc::new(RefCell::new(vec![]));
        let sink = log.clone();
        let (form, cx) = cx.add_window_view(|w, cx| {
            Form::new(
                w,
                cx,
                guarded,
                Rc::new(move |event| sink.borrow_mut().push(event)),
            )
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        Self { cx, form, log }
    }
    fn expect(&mut self, focus: &str, clicks: &[&str]) {
        let focused = self.cx.update(|w, cx| {
            self.form
                .read(cx)
                .handles
                .iter()
                .position(|h| h.is_focused(w))
                .map(|i| NAMES[i])
        });
        let lines = self.log.take();
        let actual = lines
            .iter()
            .filter_map(|s| s.strip_prefix("click "))
            .collect::<Vec<_>>();
        println!("focus={focused:?} events={lines:?}");
        assert_eq!((focused, actual.as_slice()), (Some(focus), clicks));
    }
    fn ax(&mut self, name: &str, action: Action) {
        self.cx.update(|w, cx| {
            let tree = w.probe_tree();
            let (id, _) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name))
                .unwrap();
            w.probe_action(
                ActionRequest {
                    action,
                    target_tree: TreeId::ROOT,
                    target_node: *id,
                    data: None,
                },
                cx,
            );
        });
        self.cx.run_until_parked();
    }
    fn inspect(&mut self, enabled: bool, focusable: bool, clickable: bool) -> Point<Pixels> {
        self.cx.update(|w, _| {
            let tree = w.probe_tree();
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Target"))
                .unwrap();
            assert_eq!(
                (
                    !node.is_disabled(),
                    node.supports_action(Action::Focus),
                    node.supports_action(Action::Click)
                ),
                (enabled, focusable, clickable)
            );
            let b = node.bounds().unwrap();
            let scale = f64::from(w.scale_factor());
            point(
                px(((b.x0 + b.x1) / 2. / scale) as f32),
                px(((b.y0 + b.y1) / 2. / scale) as f32),
            )
        })
    }
    fn down(&mut self, key: &'static str) {
        self.cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
    }
    fn up(&mut self, key: &'static str) {
        self.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
    }
    fn key(&mut self, key: &'static str) {
        self.down(key);
        self.up(key);
    }
    fn toggle(&mut self) {
        self.ax("Switch", Action::Click);
    }
}

fn navigate(cx: &mut TestAppContext, guarded: bool) {
    let mut t = Trial::new(cx, guarded);
    t.inspect(true, true, true);
    t.expect("Before", &[]);
    t.key("tab");
    t.expect("Target", &[]);
    t.key("space");
    t.expect("Target", &["Target"]);
    t.toggle();
    let p = t.inspect(false, true, !guarded);
    t.expect("Target", &[]);
    t.ax("Target", Action::Click);
    t.expect("Target", &[]);
    let clicks: &[&str] = if guarded {
        &[]
    } else {
        &["Target"]
    };
    for key in ["space", "enter"] {
        t.key(key);
        t.expect("Target", clicks);
    }
    t.key("tab");
    t.expect("After", &[]);
    t.key("shift-tab");
    t.expect(
        if guarded {
            "Before"
        } else {
            "Target"
        },
        &[],
    );
    t.ax("Before", Action::Focus);
    t.key("tab");
    t.expect(
        if guarded {
            "After"
        } else {
            "Target"
        },
        &[],
    );
    t.ax("Before", Action::Focus);
    t.ax("Target", Action::Focus);
    t.expect("Target", &[]);
    t.cx.simulate_click(p, Default::default());
    t.expect("Target", clicks);
    t.toggle();
    t.inspect(true, true, true);
    t.ax("Before", Action::Focus);
    t.key("tab");
    t.ax("Target", Action::Click);
    t.expect("Target", &["Target"]);
}
#[gpui::test]
fn semantic(cx: &mut TestAppContext) {
    navigate(cx, false)
}
#[gpui::test]
fn guarded(cx: &mut TestAppContext) {
    navigate(cx, true)
}

fn hold(cx: &mut TestAppContext, mouse: bool, disable: bool) {
    let mut t = Trial::new(cx, true);
    t.ax("Target", Action::Focus);
    let pos = t.inspect(true, true, true);
    if mouse {
        t.cx.simulate_mouse_down(pos, MouseButton::Left, Default::default());
    } else {
        t.down("space");
    }
    t.expect("Target", &[]);
    if disable {
        t.toggle();
        t.inspect(false, true, false);
        t.toggle();
    } else {
        t.cx.update(|w, _| w.refresh());
        t.cx.run_until_parked();
    }
    t.inspect(true, true, true);
    if mouse {
        t.cx.simulate_mouse_up(pos, MouseButton::Left, Default::default());
    } else {
        t.up("space");
    }
    t.expect(
        "Target",
        if disable {
            &[]
        } else {
            &["Target"]
        },
    );
    t.key("space");
    t.expect("Target", &["Target"]);
}
#[gpui::test]
fn keyboard_interrupted(cx: &mut TestAppContext) {
    hold(cx, false, true)
}
#[gpui::test]
fn pointer_interrupted(cx: &mut TestAppContext) {
    hold(cx, true, true)
}
#[gpui::test]
fn keyboard_redraw(cx: &mut TestAppContext) {
    hold(cx, false, false)
}
#[gpui::test]
fn pointer_redraw(cx: &mut TestAppContext) {
    hold(cx, true, false)
}

#[gpui::test]
fn keyboard_started_disabled(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, true);
    t.ax("Target", Action::Focus);
    t.toggle();
    t.inspect(false, true, false);
    t.down("space");
    t.toggle();
    t.up("space");
    t.expect("Target", &[]);
    t.key("space");
    t.expect("Target", &["Target"]);
}
