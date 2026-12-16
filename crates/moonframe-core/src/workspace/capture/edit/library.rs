//! Shared source checks run only at an explicit host review.
use {
    crate::{
        CaptureError, CaptureGrant, ComponentCapture, Node, SHELL, Workspace,
        module::{Module, Program},
        workspace::capture::{
            collect::{MAX_BYTES, check_view_budget},
            edit::same_data,
        },
    },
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
        self.checked_component_path(name, before, draws)?;
        if after.len() > MAX_BYTES {
            return Err(CaptureError::Limit);
        }
        if after.is_empty() || before == after {
            return Err(CaptureError::Unsupported);
        }
        let library = self
            .library
            .replacing(name, after)
            .ok_or(CaptureError::Missing)?;
        let mut views = Vec::with_capacity(draws.len());
        for (draw, _) in draws {
            if !draw.replay()?.matches {
                return Err(CaptureError::Replay);
            }
            let program = match (draw.source.as_deref(), draw.component.as_deref()) {
                (Some(source), None) => Program::Mod(source),
                (None, Some(component)) => Program::Component(component),
                _ => return Err(CaptureError::Unsupported),
            };
            let mut candidate =
                Module::replay(draw.owner(), program, &draw.state, &draw.props, &library)
                    .map_err(|_| CaptureError::Replay)?;
            let live = self
                .slot(draw.owner())
                .and_then(|slot| slot.module.as_ref())
                .ok_or(CaptureError::Missing)?;
            if !candidate.same_interface(live) {
                return Err(CaptureError::Unsupported);
            }
            candidate
                .rules(&draw.sheet)
                .map_err(|_| CaptureError::Replay)?;
            let (view, problems, reads) = candidate
                .render_view(&draw.app, &draw.sheet, &draw.lists, draw.strict, None)
                .map_err(|_| CaptureError::Replay)?;
            if !problems.is_empty() {
                return Err(CaptureError::Replay);
            }
            if reads != draw.reads || !same_data(&candidate, &draw.state, &draw.props)? {
                return Err(CaptureError::Unsupported);
            }
            check_view_budget(&view)?;
            views.push(view);
        }
        Ok(views)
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
