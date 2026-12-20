//! Presenting pages each frame: overlay cover tracking, placement/hiding for
//! child-window web views, and resigning keyboard focus when a page leaves
//! the layout or the user clicks outside it.

use {
    super::{Page, native},
    gpui_kit::*,
    std::{cell::RefCell, rc::Rc},
};

thread_local! {
    /// What floats over the layout this frame, by window: pages it reaches
    /// hide (on platforms without `NativeView`) or lose focus on click.
    /// [`presenter`] takes it.
    static COVERS: RefCell<Vec<(WindowId, Bounds<Pixels>)>> = const { RefCell::new(Vec::new()) };
}

/// Marks its parent as floating over the layout, so that a page under it
/// hides (Windows) or resigns focus when clicked (macOS): put it in a
/// popover, a toast or a dialog, as an extra child. It takes no space and
/// draws nothing.
pub(crate) fn cover() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            let id = window.window_handle().window_id();
            COVERS.with(|covers| covers.borrow_mut().push((id, bounds)));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// What floats over the layout of the window `id` this frame, so far as
/// its elements have laid out: all of it once painting starts.
#[cfg(all(feature = "video", target_os = "macos"))]
pub(crate) fn covers(id: WindowId) -> Vec<Bounds<Pixels>> {
    COVERS.with(|covers| {
        covers
            .borrow()
            .iter()
            .filter(|(window, _)| *window == id)
            .map(|(_, bounds)| *bounds)
            .collect()
    })
}

/// Shows each of `pages` drawn this frame where it drew, unless something
/// covers it, and hides the rest. For `NativeView`-backed pages (macOS),
/// GPUI composites and clips them directly, while this resigns focus when a
/// page stops painting or a mouse press lands outside its uncovered bounds.
pub(crate) fn presenter(pages: Vec<Rc<Page>>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            let id = window.window_handle().window_id();
            let covers: Vec<Bounds<Pixels>> = COVERS.with(|covers| {
                let mut all = covers.borrow_mut();
                let mut mine = Vec::new();
                all.retain(|(window, bounds)| {
                    if *window == id {
                        mine.push(*bounds);
                        false
                    } else {
                        true
                    }
                });
                mine
            });
            let mut shown = Vec::with_capacity(pages.len());
            for page in &pages {
                let drawn = page.drawn.take();
                if let Some(view) = &*page.native.borrow() {
                    if let Some(native_view) = view.native_view() {
                        let visible = drawn
                            .map(|(_, visible)| visible)
                            .filter(|v| v.size.width > px(0.) && v.size.height > px(0.));
                        if visible.is_none() {
                            resign_native(&native_view, view, window, cx);
                        }
                        shown.push((page.clone(), visible));
                        continue;
                    }
                    match drawn.filter(|(_, visible)| shows(*visible, &covers)) {
                        Some((bounds, visible)) => {
                            view.place(bounds, visible);
                            view.show();
                        },
                        None => view.hide(),
                    }
                }
                shown.push((page.clone(), None));
            }
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    for (page, visible) in &shown {
                        if let Some(view) = &*page.native.borrow() {
                            match view.native_view() {
                                Some(nv) if !press_hits_page(event.position, *visible, &covers) => {
                                    resign_native(&nv, view, window, cx);
                                },
                                Some(_) => {},
                                None => view.blur(),
                            }
                        }
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn resign_native(nv: &NativeView, view: &native::Native, window: &mut Window, cx: &mut App) {
    if nv.focus_handle(cx).is_focused(window) {
        window.blur(cx);
    }
    view.blur();
}

/// Whether a mouse press at `at` lands on an uncovered part of a page.
pub(super) fn press_hits_page(
    at: Point<Pixels>,
    visible: Option<Bounds<Pixels>>,
    covers: &[Bounds<Pixels>],
) -> bool {
    visible.is_some_and(|v| v.contains(&at)) && !covers.iter().any(|c| c.contains(&at))
}

/// Whether a page showing `visible` is on screen and nothing covers it.
pub(super) fn shows(visible: Bounds<Pixels>, covers: &[Bounds<Pixels>]) -> bool {
    let empty =
        |bounds: Bounds<Pixels>| bounds.size.width <= px(0.) || bounds.size.height <= px(0.);
    !empty(visible) && covers.iter().all(|cover| empty(visible.intersect(cover)))
}

/// `bounds` with each edge on the nearest whole device pixel at `scale`, so
/// the page's edges are sharp and meet the window's drawing exactly.
pub(crate) fn snap(bounds: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    if !scale.is_finite() || scale <= 0. {
        return bounds;
    }
    let edge = |value: Pixels| px((f32::from(value) * scale).round() / scale);
    Bounds::from_corners(
        point(edge(bounds.left()), edge(bounds.top())),
        point(edge(bounds.right()), edge(bounds.bottom())),
    )
}
