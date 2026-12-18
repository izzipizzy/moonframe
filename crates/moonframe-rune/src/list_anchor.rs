//! Preserve the top semantic row and its inset on a small prepend.
//! Both lookups stay inside already-built rows. No provider or Luau reads.
use {
    crate::Watched,
    moonframe_core::{ListAnchor, RowHeights, Workspace},
};

impl Watched {
    fn first(&self) -> usize {
        self.row_height
            .at(self.seen.get().offset[1] - self.padding_top, self.count)
    }

    pub(crate) fn top_anchor(&self, ws: &Workspace) -> Option<ListAnchor> {
        let pos = self.seen.get();
        if pos.viewport[1] <= 0.
            || pos.offset[1] <= self.padding_top
            || self.pending.is_some()
            || !matches!(self.row_height, RowHeights::Same(_))
        {
            return None;
        }
        let list = ws.list(&self.owner, &self.id)?;
        if list.frame.follow || list.count != self.count {
            return None;
        }
        list.row_anchor(self.first())
    }

    pub(crate) fn prepend_shift(
        &self,
        ws: &Workspace,
        anchor: &ListAnchor,
    ) -> Option<(f32, usize)> {
        let list = ws.list(&self.owner, &self.id)?;
        if list.count <= self.count
            || list.scroll_to != self.asked
            || list.frame.follow
            || list.row_height != self.row_height
        {
            return None;
        }
        let first = self.first();
        let shifted = first.checked_add(list.count - self.count)?;
        // A larger count alone could be an append. Ambiguous IDs and
        // anchors outside the rebuilt window leave the scroll alone.
        if list.anchor_index(anchor) != Some(shifted) {
            return None;
        }
        Some((
            self.row_height.top(shifted) - self.row_height.top(first),
            list.count,
        ))
    }
}
