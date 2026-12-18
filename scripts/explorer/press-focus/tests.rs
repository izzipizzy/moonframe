use crate::Form;
use gpui::{
    Entity, TestAppContext, VisualTestContext,
    accesskit::{Action, ActionRequest, TreeId},
    point, px,
};
use std::{cell::RefCell, rc::Rc};

struct Trial<'a> {
    cx: &'a mut VisualTestContext,
    view: Entity<Form>,
    log: Rc<RefCell<Vec<String>>>,
}

impl<'a> Trial<'a> {
    fn new(context: &'a mut TestAppContext) -> Self {
        let log = Rc::new(RefCell::new(vec![]));
        let sink = log.clone();
        let (view, cx) = context.add_window_view(|w, cx| {
            Form::new(w, cx, Rc::new(move |line| sink.borrow_mut().push(line)))
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        let mut trial = Self { view, cx, log };
        trial.cx.simulate_input("d");
        assert_eq!(trial.state(), ("Draft", "seedd".to_owned()));
        trial.log.take();
        trial
    }

    fn state(&mut self) -> (&'static str, String) {
        self.cx.update(|window, cx| {
            let view = self.view.read(cx);
            (view.focused(window), view.draft.clone())
        })
    }

    fn action(&mut self, name: &str, action: Action) {
        self.cx.update(|window, cx| {
            let tree = window.probe_tree();
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name))
                .unwrap();
            assert_eq!(node.is_disabled(), name == "Disabled");
            assert!(node.supports_action(action));
            window.probe_action(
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

    fn pointer(&mut self, name: &str) {
        let pos = self.cx.update(|window, _| {
            let scale = f64::from(window.scale_factor());
            let tree = window.probe_tree();
            let b = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name))
                .unwrap()
                .1
                .bounds()
                .unwrap();
            point(
                px(((b.x0 + b.x1) / 2. / scale) as f32),
                px(((b.y0 + b.y1) / 2. / scale) as f32),
            )
        });
        self.cx.simulate_click(pos, Default::default());
        self.cx.run_until_parked();
    }

    fn check(&mut self, name: &str, focus: &str, delivered: &[&str]) {
        let before = self.state();
        let receipts = self.log.take();
        self.cx.simulate_keystrokes("d");
        let after = self.state();
        println!("{name}: before={before:?} receipts={receipts:?} after={after:?}");
        let actions = receipts
            .iter()
            .filter(|s| !s.starts_with("focus "))
            .map(|s| s.split_whitespace().nth(1).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            (
                before.0,
                before.1.as_str(),
                actions.as_slice(),
                after.0,
                after.1.as_str()
            ),
            (
                focus,
                "seedd",
                delivered,
                focus,
                if focus == "Draft" {
                    "seeddd"
                } else {
                    "seedd"
                }
            )
        );
    }
}

macro_rules! press {
    ($test:ident,$name:literal,$focus:literal,$actions:expr) => {
        #[gpui::test]
        fn $test(cx: &mut TestAppContext) {
            let mut t = Trial::new(cx);
            t.action($name, Action::Click);
            t.check($name, $focus, $actions);
        }
    };
}
press!(plain, "Plain", "Draft", &["Plain"]);
press!(explicit_click, "Explicit", "Draft", &["Explicit"]);
press!(opt_in, "OptIn", "OptIn", &["OptIn"]);
press!(prevent_default, "Keep", "Draft", &["Keep"]);
press!(parent, "Parent", "Draft", &["Parent"]);
press!(child, "Child", "Draft", &["Child"]);
press!(blocked, "Back", "Draft", &[]);
press!(disabled, "Disabled", "Draft", &[]);

#[gpui::test]
fn focus_then_click(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.action("Plain", Action::Focus);
    assert_eq!(t.state().0, "Plain");
    t.action("Plain", Action::Click);
    t.check("focused", "Plain", &["Plain"]);
    t.action("Draft", Action::Focus);
    t.cx.simulate_input("d");
    assert_eq!(t.state(), ("Draft", "seeddd".to_owned()));
}

#[gpui::test]
fn explicit_focus(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.action("Plain", Action::Focus);
    t.check("focus", "Plain", &[]);
}

#[gpui::test]
fn pointer_focus(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.pointer("Plain");
    t.check("pointer", "Plain", &["Plain"]);
}
#[gpui::test]
fn pointer_prevent_default(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.pointer("Keep");
    t.check("pointer-keep", "Draft", &["Keep"]);
}
#[gpui::test]
fn pointer_occlusion(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.pointer("Back");
    t.check("pointer-back", "Front", &["Front"]);
}

#[gpui::test]
fn disabled_focus_is_separate_from_activation(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx);
    t.action("Disabled", Action::Focus);
    t.check("disabled-focus", "Disabled", &[]);
    t.action("Disabled", Action::Click);
    t.check("disabled-focused-click", "Disabled", &[]);
}
