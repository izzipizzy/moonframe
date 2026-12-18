use gpui::accesskit::{Affine, Node, Rect};
type BoundsHook = Box<dyn Fn(&mut Node)>;

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Hook,
    Parent,
    Leaf,
}

#[derive(Clone, Copy)]
enum Change {
    Rect(f64, f64),
    Missing,
    Hidden,
    Disabled,
    Withdrawn,
    Translate,
    Skew,
    Remove,
}

fn customize(node: &mut Node, change: Change, scale: f64) {
    match change {
        Change::Rect(x, end) => node.set_bounds(Rect::new(x * scale, 0., end * scale, 32. * scale)),
        Change::Missing => node.clear_bounds(),
        Change::Hidden => node.set_hidden(),
        Change::Disabled => node.set_disabled(),
        Change::Withdrawn => node.remove_action(Action::Click),
        Change::Translate => node.set_transform(Affine::translate((80. * scale, 0.))),
        Change::Skew => node.set_transform(Affine::new([1., 0.5, 0., 1., 0., 0.])),
        Change::Remove => {},
    }
}

struct CustomView {
    source: Source,
    change: Change,
    ancestor: Option<Change>,
    input: Rc<std::cell::Cell<Option<Rect>>>,
    log: Log,
}

impl Render for CustomView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let input = self.input.clone();
        let scale = f64::from(window.scale_factor());
        let source = self.source;
        let change = self.change;
        let ancestor = self.ancestor;
        let pointer = self.log.clone();
        let neighbor = self.log.clone();
        let owner = div()
            .id("owner")
            .role(Role::Link)
            .aria_label(if source == Source::Leaf {
                "Owner"
            } else {
                "Target"
            })
            .w(px(200.))
            .h(px(32.))
            .flex_shrink_0()
            .on_click(move |_, _, _| pointer.borrow_mut().push("owner"))
            .a11y_synthetic_children(move |builder| match source {
                Source::Hook => {},
                Source::Parent => customize(builder.parent_node(), change, scale),
                Source::Leaf => {
                    if matches!(change, Change::Remove) {
                        return;
                    }
                    let mut node = Node::new(Role::Link);
                    node.set_label("Target");
                    node.add_action(Action::Click);
                    node.set_bounds(Rect::new(0., 0., 64. * scale, 32. * scale));
                    customize(&mut node, change, scale);
                    let id = builder.synthetic_node_id("leaf");
                    assert!(builder.push_child(id, node));
                },
            });
        let control = Control {
            inner: owner,
            disabled: false,
            hook: Some(Box::new(move |node| {
                input.set(node.bounds());
                if source == Source::Hook {
                    customize(node, change, scale)
                }
            })),
        };
        div()
            .flex()
            .flex_row()
            .child(
                div()
                    .id("clip")
                    .role(Role::Group)
                    .w(px(96.))
                    .h(px(32.))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .a11y_synthetic_children(move |builder| {
                        if let Some(change) = ancestor {
                            customize(builder.parent_node(), change, scale);
                        }
                    })
                    .child(control),
            )
            .child(
                div()
                    .id("neighbor")
                    .role(Role::Button)
                    .w(px(180.))
                    .h(px(32.))
                    .on_click(move |_, _, _| neighbor.borrow_mut().push("neighbor")),
            )
    }
}

struct Trial<'a> {
    cx: &'a mut VisualTestContext,
    view: gpui::Entity<CustomView>,
    id: NodeId,
    log: Log,
    input: Rc<std::cell::Cell<Option<Rect>>>,
}

impl<'a> Trial<'a> {
    fn new(cx: &'a mut TestAppContext, source: Source, scale: f32) -> Self {
        let input = Rc::new(std::cell::Cell::new(None));
        let log = Log::default();
        let (view, cx) = cx.add_window_view(|_, _| CustomView {
            input: input.clone(),
            log: log.clone(),
            source,
            change: Change::Rect(16., 48.),
            ancestor: None,
        });
        cx.simulate_scale_factor_change(scale);
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        Self {
            id: target(cx),
            cx,
            view,
            log,
            input,
        }
    }
    fn change(&mut self, change: Change, ancestor: Option<Change>) {
        self.view.update(self.cx, |view, cx| {
            view.change = change;
            view.ancestor = ancestor;
            cx.notify();
        });
        self.cx.run_until_parked();
        if !matches!(change, Change::Remove) {
            assert_eq!(target(self.cx), self.id);
        }
    }
    fn bounds(&mut self) -> Option<Rect> {
        tree(self.cx)
            .nodes
            .into_iter()
            .find(|(id, _)| *id == self.id)
            .unwrap()
            .1
            .bounds()
    }
    fn click(&mut self, register: bool) -> Vec<&'static str> {
        if register {
            let log = self.log.clone();
            self.cx.update(|window, _| {
                window.on_a11y_action(self.id, Action::Click, move |_, _, _| {
                    log.borrow_mut().push("listener")
                })
            });
        }
        request(self.cx, self.id, Action::Click);
        self.log.take()
    }
}

#[gpui::test]
fn custom_hook_reads_layout_and_overrides(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, Source::Hook, 2.);
    assert_eq!(t.input.get(), Some(Rect::new(0., 0., 400., 64.)));
    assert_eq!(t.bounds(), Some(Rect::new(32., 0., 96., 64.)));
    assert_eq!(t.click(true), ["listener"]);
}

#[gpui::test]
fn custom_fallback_respects_clip(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, Source::Hook, 1.);
    t.change(Change::Rect(80., 140.), None);
    assert_eq!(t.click(false), ["owner"]);
    assert_eq!(t.bounds(), Some(Rect::new(80., 0., 96., 32.)));
    t.change(Change::Rect(100., 160.), None);
    assert!(t.click(false).is_empty());
    t.cx.simulate_click(point(px(130.), px(16.)), Default::default());
    assert_eq!(t.log.take(), ["neighbor"]);
}

fn eligibility(cx: &mut TestAppContext, source: Source) {
    let mut t = Trial::new(cx, source, 2.);
    let mut received = Vec::new();
    for change in [
        Change::Rect(80., 144.),
        Change::Rect(104., 140.),
        Change::Missing,
        Change::Hidden,
        Change::Disabled,
        Change::Withdrawn,
        Change::Rect(12., 24.),
    ] {
        t.change(change, None);
        received.push(t.click(true));
    }
    assert_eq!(
        received,
        [
            vec!["listener"],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec!["listener"]
        ]
    );
}

#[gpui::test]
fn custom_hook_visibility(cx: &mut TestAppContext) {
    eligibility(cx, Source::Hook);
}

#[gpui::test]
fn late_parent_changes(cx: &mut TestAppContext) {
    eligibility(cx, Source::Parent);
}

#[gpui::test]
fn synthetic_visibility(cx: &mut TestAppContext) {
    eligibility(cx, Source::Leaf);
}

#[gpui::test]
fn synthetic_no_pointer_or_stale_dispatch(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, Source::Leaf, 1.);
    assert!(t.click(false).is_empty());
    assert_eq!(t.click(true), ["listener"]);
    t.change(Change::Remove, None);
    assert!(tree(t.cx).nodes.iter().all(|(id, _)| *id != t.id));
    assert!(t.click(true).is_empty());
}

#[gpui::test]
fn translated_and_skewed_leaf(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, Source::Leaf, 2.);
    t.change(Change::Translate, None);
    assert_eq!(t.bounds(), Some(Rect::new(0., 0., 32., 64.)));
    assert_eq!(t.click(true), ["listener"]);
    t.change(Change::Skew, None);
    assert!(t.click(true).is_empty());
}

#[gpui::test]
fn late_ancestor_revokes_descendants(cx: &mut TestAppContext) {
    let mut t = Trial::new(cx, Source::Hook, 1.);
    for ancestor in [Change::Hidden, Change::Disabled, Change::Translate] {
        t.change(Change::Rect(20., 40.), Some(ancestor));
        assert!(t.click(true).is_empty());
    }
    t.change(Change::Rect(20., 40.), None);
    assert_eq!(t.click(true), ["listener"]);
}
