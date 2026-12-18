//! Resolve click eligibility only after both element hooks have finished.
//! AccessKit uses physical pixels, while GPUI dispatches in logical pixels.
use crate::{A11ySubtreeBuilder, Bounds, Pixels, Point, point, px};
use accesskit::{Action, Affine, Node, NodeId, Rect, Role};
use gpui_util::collections::FxHashMap;

pub(crate) enum ClickTarget {
    ListenerOnly,
    Element(Point<Pixels>),
}

#[derive(Default)]
pub(crate) struct ClickTargets {
    by_id: FxHashMap<NodeId, ClickTarget>,
    order: Vec<NodeId>,
    ancestors: Context,
}

#[derive(Default, Clone, Copy, PartialEq)]
struct Context {
    transform: Affine,
    blocked: bool,
}

impl Context {
    fn child(self, node: &Node) -> Self {
        Self {
            transform: node
                .transform()
                .map_or(self.transform, |local| self.transform * *local),
            blocked: self.blocked || node.is_hidden() || node.is_disabled(),
        }
    }
}

pub(crate) struct Scope {
    parent: Context,
    start: usize,
}

impl ClickTargets {
    pub(crate) fn clear(&mut self) {
        self.by_id.clear();
        self.order.clear();
        self.ancestors = Context::default();
    }

    pub(crate) fn get(&self, id: &NodeId) -> Option<&ClickTarget> {
        self.by_id.get(id)
    }

    fn insert(&mut self, id: NodeId, target: ClickTarget) {
        self.order.push(id);
        self.by_id.insert(id, target);
    }

    pub(crate) fn enter(&mut self, node: &Node) -> Scope {
        let parent = self.ancestors;
        self.ancestors = parent.child(node);
        Scope {
            parent,
            start: self.order.len(),
        }
    }
}

impl A11ySubtreeBuilder<'_> {
    pub(crate) fn finish_clicks(
        self,
        visible: Bounds<Pixels>,
        scale: f32,
        scope: Scope,
        targets: &mut ClickTargets,
    ) {
        let initial = std::mem::replace(&mut targets.ancestors, scope.parent);
        let Some(parent) = self.nodes.nodes_stack.last_mut() else {
            return;
        };
        let context = scope.parent.child(parent);
        // parent_node() can mutate the ancestor after real children prepaint.
        // Discard obsolete registrations once, without walking the subtree.
        if initial != context {
            for id in targets.order.drain(scope.start..) {
                targets.by_id.remove(&id);
            }
        }
        let children = &mut self.nodes.all_nodes[self.leaves_from..];
        if scope.parent.blocked || (!needs_bounds(parent) && children.is_empty()) {
            return;
        }

        let clip = Rect::new(
            f64::from(visible.origin.x.0 * scale),
            f64::from(visible.origin.y.0 * scale),
            f64::from(visible.bottom_right().x.0 * scale),
            f64::from(visible.bottom_right().y.0 * scale),
        );
        let transform = context.transform;
        if let Some(center) = clip_target(parent, transform, clip) {
            targets.insert(
                self.parent_id,
                ClickTarget::Element(point(
                    px(center.x as f32 / scale),
                    px(center.y as f32 / scale),
                )),
            );
        }
        if parent.is_hidden() || parent.is_disabled() {
            return;
        }
        for (id, child) in children {
            let local = child.transform().copied().unwrap_or_default();
            if clip_target(child, transform * local, clip).is_some() {
                // Synthetic leaves never had their own GPUI hitbox. A pointer
                // fallback could activate the owning element or a sibling.
                targets.insert(*id, ClickTarget::ListenerOnly);
            }
        }
    }
}

fn needs_bounds(node: &Node) -> bool {
    node.supports_action(Action::Click) || node.role() == Role::Button
}

fn clip_target(node: &mut Node, transform: Affine, clip: Rect) -> Option<accesskit::Point> {
    if !needs_bounds(node) || node.is_hidden() {
        return None;
    }
    let bounds = node.bounds()?;
    let [_, b, c, _, _, _] = transform.as_coeffs();
    // A rotated or skewed bounding box can include points outside the target.
    if b != 0.
        || c != 0.
        || !transform.is_finite()
        || !transform.inverse().is_finite()
        || ![bounds.x0, bounds.y0, bounds.x1, bounds.y1]
            .into_iter()
            .all(f64::is_finite)
        || bounds.width() <= 0.
        || bounds.height() <= 0.
    {
        return None;
    }

    let screen = if transform == Affine::IDENTITY {
        bounds
    } else {
        transform.transform_rect_bbox(bounds)
    };
    let visible = screen.intersect(clip);
    if screen != visible {
        node.set_bounds(if transform == Affine::IDENTITY {
            visible
        } else {
            transform.inverse().transform_rect_bbox(visible)
        });
    }
    if visible.is_empty() || node.is_disabled() || !node.supports_action(Action::Click) {
        return None;
    }
    Some(accesskit::Point::new(
        visible.x0.midpoint(visible.x1),
        visible.y0.midpoint(visible.y1),
    ))
}
