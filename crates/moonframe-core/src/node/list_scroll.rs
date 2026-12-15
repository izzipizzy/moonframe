//! Where a `ui.list` is asked to scroll.

use crate::{Data, List, Node, SemanticAction};

/// Identity of a row within one mounted list. Hosts retain the top row's
/// identity and pixel inset, never a copy of the row or its click payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListAnchor {
    Explicit(String),
    Semantic(SemanticAction),
}

fn explicit(row: &Node) -> Option<&str> {
    match row {
        Node::Stack(stack) => stack.key.as_deref(),
        _ => None,
    }
}

impl List {
    /// Capture a zero-based row in the built window. An explicit key takes
    /// precedence. Only unambiguous semantic targets can stand in for keys.
    pub fn row_anchor(&self, index: usize) -> Option<ListAnchor> {
        let row = self.rows.get(index.checked_sub(self.start)?)?;
        if let Some(key) = explicit(row) {
            return Some(ListAnchor::Explicit(key.to_owned()));
        }
        let action = row.semantic_action()?;
        self.semantic_index(action)?;
        Some(ListAnchor::Semantic(action.clone()))
    }

    /// Resolve in already-built rows only. No provider or Luau calls.
    pub fn anchor_index(&self, anchor: &ListAnchor) -> Option<usize> {
        match anchor {
            ListAnchor::Explicit(key) => {
                let offset = self
                    .rows
                    .iter()
                    .position(|row| explicit(row) == Some(key))?;
                self.start.checked_add(offset)
            },
            ListAnchor::Semantic(action) => self.semantic_index(action),
        }
    }

    fn semantic_index(&self, action: &SemanticAction) -> Option<usize> {
        let mut found =
            self.rows.iter().enumerate().filter(|(_, row)| {
                row.semantic_action() == Some(action) && explicit(row).is_none()
            });
        let (offset, _) = found.next()?;
        if found.next().is_some() {
            return None;
        }
        self.start.checked_add(offset)
    }
}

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
