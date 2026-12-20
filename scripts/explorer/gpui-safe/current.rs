//! Disposable prepaint experiment. Only used by the archived GPUI tests.
use {
    crate::{
        motion::Motion,
        render::{Cx, Draw, MAX_DRAWN, Painter, Place, ends, list::leaving},
    },
    gpui_kit::{component::ActiveTheme, *},
    moonframe_core::{List, Node, RowHeights, Scroll},
    std::cell::RefCell,
};

thread_local! {
    static CURRENT: bool = std::env::var_os("GPUI_CURRENT").is_some();
    static COUNTS: RefCell<Vec<(String, usize, usize, bool)>> = RefCell::default();
}

pub(crate) fn take() -> Vec<(String, usize, usize, bool)> {
    COUNTS.take()
}

pub(super) fn record(owner: &str, built: usize, native: usize, late: bool) {
    COUNTS.with_borrow_mut(|v| v.push((owner.to_owned(), built, native, late)));
}

// Bound the extra allocation and classification work even on a fresh frame.
// This is a node cap, not a bound on bytes in a text or message.
const MAX_SNAPSHOT: usize = 2048;

pub(super) struct Reservation(usize);

// Preflight every buffered node, including offscreen descendants. Spend nothing
// on rejection. MAX_DRAWN itself belongs to the eager diagnostic element.
fn charge(rows: &[Node], drawn: &mut usize) -> Option<Reservation> {
    let available = (MAX_DRAWN - 1).checked_sub(*drawn)?.min(MAX_SNAPSHOT);
    let mut remaining = available;
    for row in rows {
        visit(row, true, &mut remaining)?;
    }
    let cost = available - remaining;
    *drawn = drawn.checked_add(cost)?;
    Some(Reservation(cost))
}

fn visit(node: &Node, root: bool, remaining: &mut usize) -> Option<()> {
    *remaining = remaining.checked_sub(1)?;
    match node {
        Node::Stack(s)
            if (root || s.key.is_none())
                && s.keys.is_empty()
                && s.look.state.is_none()
                && !s.drag
                && s.pointer.is_none()
                && s.outside.is_none()
                && s.ends.is_none()
                && s.measure.is_none()
                && s.scroll_to.is_none()
                && !s.frame.follow
                && s.frame.scroll == Scroll::No =>
        {
            for child in &s.children {
                visit(child, false, remaining)?;
            }
            Some(())
        },
        Node::Text(t) if t.look.state.is_none() && t.syntax.is_none() => Some(()),
        Node::Icon(i) if !i.spin && i.look.state.is_none() => Some(()),
        Node::Spacer | Node::Divider => Some(()),
        _ => None,
    }
}

// Stack::draw clears prior scroll requests even on a plain stack. Keep that
// cleanup in the real frame for every path, including those outside the clip.
fn reset_scroll(node: &Node, painter: &mut Painter, place: &Place) {
    if let Node::Stack(stack) = node {
        painter.motion.scroll_to(&place.path, None);
        ends::not_asked(painter, place);
        for (index, child) in stack.children.iter().enumerate() {
            if matches!(child, Node::Stack(_)) {
                reset_scroll(child, painter, &place.child(index, stack.direction));
            }
        }
    }
}

pub(super) fn reserve(list: &List, painter: &mut Painter, place: &Place) -> Option<Reservation> {
    if !CURRENT.with(|enabled| *enabled)
        || list.rows.is_empty()
        || painter.sink.is_some()
        || painter.preview
        || painter.in_drag
        || painter.in_kept
        || painter.root.is_some()
        || painter.cached.as_ref().is_some_and(|cache| cache.keeping)
        || painter.under_layers()
        || !painter.outside.is_empty()
        || !painter.reveal.is_empty()
        || !painter.anchoring.is_empty()
        || crate::zoom::scale() != 1.
        || !matches!(list.row_height, RowHeights::Same(h) if h > 0. && h.fract() == 0.)
    {
        return None;
    }
    let reservation = charge(&list.rows, &mut painter.drawn)?;
    for (offset, node) in list.rows.iter().enumerate() {
        reset_scroll(
            node,
            painter,
            &leaving::row_place(place, node, list.start + offset),
        );
    }
    Some(reservation)
}

pub(super) fn deferred(list: &List, place: &Place, reserved: Reservation, cx: Cx) -> AnyElement {
    // Own exactly the checked rows until prepaint, even if the same list id
    // is reused. No second workspace lookup or comparison by address.
    let nodes = list.rows.clone();
    let start = list.start;
    let height = list.row_height.clone();
    let app = cx.entity();
    let (owner, path, parent) = (place.owner.to_owned(), place.path.clone(), place.parent);
    canvas(
        move |bounds, window, cx| {
            let clip = window.content_mask().bounds;
            let mut root = app.update(cx, |app, cx| {
                let place = Place {
                    owner: &owner,
                    path,
                    parent,
                    crumb: None,
                };
                let mut motion = Motion::default();
                let mut painter = Painter::new(
                    &app.workspace,
                    &mut motion,
                    #[cfg(feature = "terminal")]
                    &mut app.terminals,
                    &app.inputs,
                    None,
                    cx.theme(),
                )
                .kept_in(window.window_handle().window_id());
                // The ordinary draw guard now limits this painter to its slice.
                painter.drawn = MAX_DRAWN - 1 - reserved.0;
                let mut rows = Vec::new();
                for (offset, node) in nodes.iter().enumerate() {
                    let index = start + offset;
                    let top = px(height.top(index));
                    let h = px(height.height(index));
                    let y = bounds.top() + top;
                    if y >= clip.bottom() || y + h <= clip.top() {
                        continue;
                    }
                    let child =
                        node.draw(&mut painter, &leaving::row_place(&place, node, index), cx);
                    rows.push(
                        div()
                            .absolute()
                            .top(top)
                            .left_0()
                            .right_0()
                            .h(h)
                            .flex()
                            .flex_col()
                            .justify_center()
                            .overflow_hidden()
                            .child(child),
                    );
                }
                assert!(painter.drawn < MAX_DRAWN);
                record(&owner, nodes.len(), rows.len(), true);
                let done = painter.finish();
                assert!(
                    !done.animating
                        && done.focus_keys.is_empty()
                        && done.key_layers.is_empty()
                        && done.live_again.is_empty()
                        && done.list_requests.is_empty()
                );
                div()
                    .relative()
                    .size_full()
                    .children(rows)
                    .into_any_element()
            });
            root.prepaint_as_root(
                bounds.origin,
                bounds.size.map(AvailableSpace::Definite),
                window,
                cx,
            );
            root
        },
        |_, mut root, window, cx| root.paint(window, cx),
    )
    .absolute()
    .size_full()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use crate::render::{
        MAX_DRAWN,
        list::current::{MAX_SNAPSHOT, charge},
    };
    use moonframe_core::Node;

    #[test]
    fn panes_share_the_frame_and_the_diagnostic_stays_eager() {
        let rows = [Node::Spacer, Node::Divider];
        let mut drawn = MAX_DRAWN - 4;
        assert_eq!(charge(&rows, &mut drawn).unwrap().0, 2);
        assert!(charge(&rows, &mut drawn).is_none());
        assert_eq!(drawn, MAX_DRAWN - 2);
        assert_eq!(charge(&rows[..1], &mut drawn).unwrap().0, 1);
        assert!(charge(&rows[..1], &mut drawn).is_none());
        assert_eq!(drawn, MAX_DRAWN - 1);
        let mut exhausted = usize::MAX;
        assert!(charge(&rows, &mut exhausted).is_none());
        assert_eq!(exhausted, usize::MAX);
    }

    #[test]
    fn excessive_snapshots_charge_nothing() {
        let rows = vec![Node::Spacer; MAX_SNAPSHOT + 1];
        let mut drawn = 5;
        assert!(charge(&rows, &mut drawn).is_none());
        assert_eq!(drawn, 5);
        assert_eq!(
            charge(&rows[..MAX_SNAPSHOT], &mut drawn).unwrap().0,
            MAX_SNAPSHOT
        );
    }
}
