//! Shared source checks run only at an explicit host review.
mod job;
pub use job::ComponentReplay;

use {
    crate::{CaptureError, CaptureGrant, ComponentCapture, Node, SHELL, Workspace},
    std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
    },
};

impl Workspace {
    /// Discover every loaded consumer of one host-authorized component
    /// from a picked owner and its draw revision. The grants are the
    /// host's independent allowlist, never supplied by a peer. Unused
    /// grants are ignored. A missing grant denies the whole result.
    ///
    /// Returns only matching caller-supplied grants and current revisions.
    /// No component is evaluated and no state, tree or input is copied.
    /// Capture with these revisions, then recheck all the draws with
    /// [`Self::checked_component_path`] at approval, including on undo.
    pub fn component_consumers<'a>(
        &self,
        name: &str,
        picked: &str,
        revision: &str,
        grants: &[CaptureGrant<'a>],
    ) -> Result<Vec<(CaptureGrant<'a>, String)>, CaptureError> {
        let mut allowed = BTreeMap::new();
        for &grant in grants {
            if allowed.insert(grant.owner, grant).is_some() {
                return Err(CaptureError::Denied);
            }
        }
        if !allowed.contains_key(picked) || self.library.loaded_source(name).is_none() {
            return Err(CaptureError::Denied);
        }
        if !self.scopes.is_empty() {
            return Err(CaptureError::Unsupported);
        }
        // Resolve the complete allowlist before inspecting any peer draw.
        // A denied consumer must never be exposed to a caller callback.
        let mut consumers = Vec::new();
        self.visit_consumers(name, |owner| {
            consumers.push(allowed.remove(owner).ok_or(CaptureError::Denied)?);
            Ok(())
        })?;
        if allowed.contains_key(picked) {
            return Err(CaptureError::Denied);
        }
        consumers
            .into_iter()
            .map(|grant| {
                let (slot, _) = self.capture_slot(grant.owner, grant, None)?;
                let current = slot.action_revision(grant.owner);
                if grant.owner == picked && current != revision {
                    return Err(CaptureError::Stale);
                }
                Ok((grant, current))
            })
            .collect()
    }

    /// Require one current draw per VM that loaded this component, including
    /// transitive imports, mounted components and inactive owners. Reject
    /// scoped projects. No disk access or code execution.
    /// The host must authorize future uses of the file separately.
    pub fn checked_component_path(
        &self,
        name: &str,
        before: &str,
        draws: &[(&ComponentCapture, CaptureGrant<'_>)],
    ) -> Result<&Path, CaptureError> {
        if draws.is_empty() {
            return Err(CaptureError::Denied);
        }
        if !self.scopes.is_empty() {
            return Err(CaptureError::Unsupported);
        }
        let (path, source) = self
            .library
            .loaded_source(name)
            .ok_or(CaptureError::Missing)?;
        if source != before {
            return Err(CaptureError::Stale);
        }
        let mut approved = BTreeSet::new();
        for (draw, grant) in draws {
            if !approved.insert(draw.owner.as_str()) {
                return Err(CaptureError::Denied);
            }
            draw.review_slot(self, *grant)?;
            if draw.library.loaded_source(name) != Some((path, before)) {
                return Err(CaptureError::Stale);
            }
        }
        self.visit_consumers(name, |owner| {
            approved
                .remove(owner)
                .then_some(())
                .ok_or(CaptureError::Denied)
        })?;
        if !approved.is_empty() {
            return Err(CaptureError::Denied);
        }
        Ok(path)
    }

    /// Host-only, synchronous preview of an independently trusted file.
    /// Validate all permissions before running any code. Rebuild every draw
    /// in order with the same state, props, app lens, list windows and words.
    /// No initializer, live VM, provider or message queue participates.
    /// Keep the returned trees private and off the window's rendering path.
    pub fn preview_component_change(
        &self,
        name: &str,
        before: &str,
        after: &str,
        draws: &[(&ComponentCapture, CaptureGrant<'_>)],
    ) -> Result<Vec<Node>, CaptureError> {
        Ok(self
            .prepare_component_change(name, before, after, draws)?
            .run()?
            .into_iter()
            .map(|(_, candidate)| candidate)
            .collect())
    }

    fn visit_consumers(
        &self,
        name: &str,
        mut visit: impl FnMut(&str) -> Result<(), CaptureError>,
    ) -> Result<(), CaptureError> {
        let owners = std::iter::once((SHELL, &self.shell))
            .chain(self.mods.iter().map(|(key, slot)| (key.as_str(), slot)))
            .chain(
                self.instances
                    .iter()
                    .map(|(key, mounted)| (key.as_str(), &mounted.slot)),
            )
            .chain(self.demos.iter().map(|(key, slot)| (key.as_str(), slot)));
        for (owner, slot) in owners {
            if let Some(module) = &slot.module
                && module
                    .has_loaded_component(name)
                    .map_err(|_| CaptureError::Broken)?
            {
                visit(owner)?;
            }
        }
        Ok(())
    }
}

impl ComponentCapture {
    /// A mounted component has its own update state and no mod source.
    pub fn is_component_instance(&self) -> bool {
        self.component.is_some()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
