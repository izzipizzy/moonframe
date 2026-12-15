//! Where a `ui.list` is asked to scroll.

use crate::Data;

/// A list's `scroll_to`, acted on when it changes: a new `seq` asks again
/// for the same place.
#[derive(Clone, Debug, PartialEq)]
pub struct ListScrollTo {
    pub to: ListScroll,
    pub seq: Data,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListScroll {
    /// Reveal this row (one-based), scrolling only as far as needed.
    Row(usize),
    /// Scroll this many pixels down: a `y` the list's `range` told, to
    /// put it back where it was.
    Y(f32),
}

impl ListScroll {
    /// Minimal offset to reveal a row in a viewport, or the requested pixel offset.
    /// The renderer clamps to the content and supplies the top padding in points.
    pub fn offset(
        self,
        scrolled: f32,
        height: f32,
        padding: f32,
        heights: &crate::RowHeights,
        count: usize,
    ) -> f32 {
        match self {
            ListScroll::Y(y) => y,
            ListScroll::Row(row) => {
                let index = row.min(count).saturating_sub(1);
                if count == 0 {
                    return scrolled;
                }
                let top = padding + heights.top(index);
                let bottom = top + heights.height(index);
                if top < scrolled {
                    top
                } else if bottom > scrolled + height {
                    (bottom - height).min(top)
                } else {
                    scrolled
                }
            },
        }
    }
}
