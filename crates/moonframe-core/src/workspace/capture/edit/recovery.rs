//! Explicitly stage the old source against a newer draw of the same edit.

use crate::{CaptureError, CaptureGrant, EditPreview, EditUndo, Workspace};

impl EditUndo {
    /// Preview the original source on the latest inputs after a later draw
    /// has invalidated strict undo. This stages a fresh VM, so only serialized
    /// state and props survive. Apply the returned preview separately.
    pub fn preview_recovery(
        &self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
    ) -> Result<EditPreview, CaptureError> {
        let edit = self.exchange.as_ref().ok_or(CaptureError::Stale)?;
        let (slot, _) = ws.capture_slot(&edit.owner, grant, Some(edit.lifetime))?;
        let revision = slot.action_revision(&edit.owner);
        // Even byte-identical replacement starts a different edit history.
        if slot.loads != edit.loads || revision == edit.revision {
            return Err(CaptureError::Stale);
        }

        let original = edit
            .module
            .capture_source
            .as_deref()
            .ok_or(CaptureError::Unsupported)?;
        let current = ws.capture_component(&edit.owner, &revision, grant)?;
        // Staging checks the loaded bytes against the installed source.
        // The edited text may have scrolled out of the current list window.
        current.stage_edit(ws, grant, &edit.source, original, edit.presentation, true)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
