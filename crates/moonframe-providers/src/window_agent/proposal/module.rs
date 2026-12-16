//! Host-only review for a complete local module. No transport request
//! creates one or supplies the program. A source edit affects all mounts.
use {
    crate::window_agent::proposal::ApprovedPatch,
    moonframe_core::{CaptureError, CaptureGrant, ComponentCapture, MAX_SOURCE, Node, Workspace},
};

/// A proposed change tied to one captured owner and the exact program
/// the host reviewed. Dropping it declines the edit. The host must check
/// the candidate in isolation and authorize the entire module separately.
pub struct ModuleReview<'a> {
    draw: &'a ComponentCapture,
    module: &'a str,
    before: &'a str,
    after: &'a str,
}

impl<'a> ModuleReview<'a> {
    pub fn new(
        draw: &'a ComponentCapture,
        module: &'a str,
        before: &'a str,
        after: &'a str,
    ) -> Result<Self, CaptureError> {
        validate(module, before, after)?;
        Ok(Self {
            draw,
            module,
            before,
            after,
        })
    }

    /// Consume a trusted host decision. Check the draw, loaded source and
    /// fresh disk baseline again. The worker also checks the destination
    /// and displaced bytes before publishing into a disposable project.
    pub fn approve(
        self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        current_source: &str,
    ) -> Result<ApprovedPatch, CaptureError> {
        let path = self
            .draw
            .checked_module_path(ws, grant, self.module, self.before)?;
        if current_source != self.before {
            return Err(CaptureError::Stale);
        }
        Ok(ApprovedPatch {
            owner: self.module.to_owned(),
            source: Some(path.to_owned()),
            before: self.before.to_owned(),
            after: self.after.to_owned(),
        })
    }
}

fn validate(module: &str, before: &str, after: &str) -> Result<(), CaptureError> {
    if !moonframe_core::entries::module_name(module) || module.contains(':') {
        return Err(CaptureError::Denied);
    }
    if before.len().max(after.len()) > MAX_SOURCE {
        return Err(CaptureError::Limit);
    }
    if before == after || after.is_empty() {
        return Err(CaptureError::Unsupported);
    }
    Ok(())
}

/// Host decision covering a shared library file and every loaded consumer.
/// The host separately checks the candidate and authorizes the whole file,
/// including its future uses. This is never a transport operation.
pub struct ComponentReview<'a> {
    name: &'a str,
    before: &'a str,
    after: &'a str,
}

impl<'a> ComponentReview<'a> {
    pub fn new(name: &'a str, before: &'a str, after: &'a str) -> Result<Self, CaptureError> {
        validate(name, before, after)?;
        Ok(Self {
            name,
            before,
            after,
        })
    }

    /// Bind every candidate tree to its exact capture. No re-capture or
    /// substitution of a newer peer is possible at approval. The host must
    /// authorize all source before this synchronous isolated evaluation.
    pub fn preview<'d>(
        self,
        ws: &Workspace,
        draws: &[(&'d ComponentCapture, CaptureGrant<'d>)],
    ) -> Result<ComponentPreview<'a, 'd>, CaptureError> {
        let views = ws.preview_component_change(self.name, self.before, self.after, draws)?;
        Ok(self.bind(draws.to_vec(), views))
    }

    /// Called only after synchronous replay or the matching worker ticket.
    pub(in crate::window_agent::proposal) fn bind<'d>(
        self,
        draws: Vec<(&'d ComponentCapture, CaptureGrant<'d>)>,
        views: Vec<Node>,
    ) -> ComponentPreview<'a, 'd> {
        ComponentPreview {
            review: self,
            draws,
            views,
        }
    }

    /// For previously supported mod-only reviews with independent previews.
    /// Mounted components always require a bound preview of their own state.
    pub fn approve(
        self,
        ws: &Workspace,
        draws: &[(&ComponentCapture, CaptureGrant<'_>)],
        current_source: &str,
    ) -> Result<ApprovedPatch, CaptureError> {
        if draws.iter().any(|(draw, _)| draw.is_component_instance()) {
            return Err(CaptureError::Unsupported);
        }
        self.finish(ws, draws, current_source)
    }

    /// Check the exact set of fresh host-granted draws at decision time.
    /// The worker independently checks the destination and original bytes.
    fn finish(
        self,
        ws: &Workspace,
        draws: &[(&ComponentCapture, CaptureGrant<'_>)],
        current_source: &str,
    ) -> Result<ApprovedPatch, CaptureError> {
        if current_source != self.before {
            return Err(CaptureError::Stale);
        }
        let path = ws.checked_component_path(self.name, self.before, draws)?;
        Ok(ApprovedPatch {
            owner: format!("component:{}", self.name),
            source: Some(path.to_owned()),
            before: self.before.to_owned(),
            after: self.after.to_owned(),
        })
    }
}

/// One trusted review decision. Keep the trees private. Dropping cancels it.
pub struct ComponentPreview<'a, 'd> {
    review: ComponentReview<'a>,
    draws: Vec<(&'d ComponentCapture, CaptureGrant<'d>)>,
    views: Vec<Node>,
}

impl ComponentPreview<'_, '_> {
    pub fn view(&self, owner: &str) -> Option<&Node> {
        self.draws
            .iter()
            .zip(&self.views)
            .find_map(|((draw, _), view)| (draw.owner() == owner).then_some(view))
    }

    /// The host must still authorize the whole file and all grants. Recheck
    /// the original membership, every draw and the fresh disk baseline.
    pub fn approve(
        self,
        ws: &Workspace,
        current_source: &str,
    ) -> Result<ApprovedPatch, CaptureError> {
        self.review.finish(ws, &self.draws, current_source)
    }
}
