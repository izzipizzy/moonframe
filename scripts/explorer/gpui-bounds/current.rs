//! Disposable prepaint experiment. Only used by the archived GPUI tests.
use {
    crate::{
        motion::Motion,
        render::{Cx, Draw, Painter, Place, list::leaving},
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

// Restrict the experiment to simple static subtrees. A keyed root still
// participates in list planning. Reject nested keys and stateful controls.
fn simple(node: &Node, root: bool) -> bool {
    match node {
        Node::Stack(s) => {
            (root || s.key.is_none())
                && s.keys.is_empty()
                && s.look.state.is_none()
                && !s.drag
                && s.pointer.is_none()
                && s.outside.is_none()
                && s.ends.is_none()
                && s.measure.is_none()
                && s.scroll_to.is_none()
                && s.frame.scroll == Scroll::No
                && s.children.iter().all(|n| simple(n, false))
        },
        Node::Text(t) => t.look.state.is_none(),
        Node::Icon(i) => !i.spin && i.look.state.is_none(),
        Node::Spacer | Node::Divider => true,
        _ => false,
    }
}

pub(super) fn eligible<'w>(list: &'w List, painter: &Painter<'w, '_>, place: &Place<'w>) -> bool {
    CURRENT.with(|enabled| *enabled)
        && !list.rows.is_empty()
        && painter.sink.is_none()
        && !painter.preview
        && !painter.in_drag
        && painter.reveal.is_empty()
        && painter.anchoring.is_empty()
        && matches!(list.row_height, RowHeights::Same(_))
        && painter
            .workspace
            .list(place.owner, &list.id)
            .is_some_and(|l| std::ptr::eq(l, list))
        && list.rows.iter().all(|n| {
            simple(n, true)
                && match n {
                    Node::Stack(s) if s.key.is_some() => {
                        painter.keyed_transition(s, place).is_none()
                    },
                    _ => true,
                }
        })
}

pub(super) fn deferred(list: &List, place: &Place, cx: Cx) -> AnyElement {
    let app = cx.entity();
    let (owner, id, path, parent) = (
        place.owner.to_owned(),
        list.id.clone(),
        place.path.clone(),
        place.parent,
    );
    canvas(
        move |bounds, window, cx| {
            let clip = window.content_mask().bounds;
            let mut root = app.update(cx, |app, cx| {
                let Some(list) = app.workspace.list(&owner, &id) else {
                    panic!("list changed within frame")
                };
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
                let mut rows = Vec::new();
                for (offset, node) in list.rows.iter().enumerate() {
                    let index = list.start + offset;
                    let top = crate::zoom::px(list.row_height.top(index));
                    let h = crate::zoom::px(list.row_height.height(index));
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
                record(&owner, list.rows.len(), rows.len(), true);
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
