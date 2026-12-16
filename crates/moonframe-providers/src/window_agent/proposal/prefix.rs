//! A host-approved Luau component opts into one literal presentation edit.
//! A queued request carries no write authority. Keep all source, trees and
//! the undo capability on the host side of the protocol.
use {
    crate::window_agent::proposal::{
        ApprovedPatch,
        module::{ComponentPreview, ComponentReview},
    },
    moonframe_core::{
        CaptureError, CaptureGrant, ComponentCapture, ComponentReplay, Data, MAX_SOURCE, Node,
        ReasonDisplay, SemanticAction, Workspace,
    },
    std::{path::PathBuf, sync::Arc},
};

const MARKER: &str = r#"local DISABLED_REASON_PREFIX = """#;

pub fn valid_prefix(prefix: &str) -> bool {
    prefix.len() <= 48
        && prefix.bytes().any(|b| b.is_ascii_alphabetic())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b':' | b'-'))
}

// Accept only the first statement after blank lines and simple line comments.
// This excludes strings, block comments, local scopes and other initializers.
// The one other mention must be the display concatenation.
fn rewrite(before: &str, prefix: &str) -> Result<String, CaptureError> {
    if !valid_prefix(prefix) {
        return Err(CaptureError::Unsupported);
    }
    if before.len() > MAX_SOURCE - prefix.len() {
        return Err(CaptureError::Limit);
    }
    let first = before
        .lines()
        .find(|line| !line.trim().is_empty() && !line.starts_with("-- "));
    if first != Some(MARKER)
        || before.lines().any(|line| line.contains('\r'))
        || before.matches("DISABLED_REASON_PREFIX").count() != 2
        || !before.contains("DISABLED_REASON_PREFIX .. ")
    {
        return Err(CaptureError::Unsupported);
    }
    let offset = before.find(MARKER).ok_or(CaptureError::Unsupported)? + MARKER.len() - 1;
    let mut after = before.to_owned();
    after.insert_str(offset, prefix);
    Ok(after)
}

#[derive(Clone)]
struct Pick {
    name: String,
    owner: String,
    revision: String,
    target: SemanticAction,
    path: PathBuf,
    line: u32,
}

impl Pick {
    fn check(
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
        name: &str,
        before: &str,
    ) -> Result<Self, CaptureError> {
        let target = saved.picked_action().ok_or(CaptureError::Denied)?;
        saved.check_picked_component(ws, grant, name, before, saved.revision(), target)?;
        let report = ws
            .explain_row(saved.owner(), target, false)
            .map_err(|_| CaptureError::Denied)?;
        let declared = report.get("declared").ok_or(CaptureError::Denied)?;
        let display = declared.get("reason_display").ok_or(CaptureError::Denied)?;
        if declared
            .get("action")
            .and_then(|a| a.get("enabled"))
            .and_then(Data::as_bool)
            != Some(false)
            || display.get("key").and_then(Data::as_str) != Some("disabled_reason_prefix")
        {
            return Err(CaptureError::Denied);
        }
        let line = display
            .get("source_line")
            .and_then(Data::as_i64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or(CaptureError::Denied)?;
        let path = ws
            .slot(saved.owner())
            .and_then(|s| s.source())
            .ok_or(CaptureError::Denied)?;
        Ok(Self {
            name: name.into(),
            owner: saved.owner().into(),
            revision: saved.revision().into(),
            target: target.clone(),
            path: path.to_owned(),
            line,
        })
    }
}

/// Exact, unapproved candidate for the trusted host. No path or code comes
/// from the client. The name and baseline are an independent host policy.
pub struct PrefixEdit {
    pub(in crate::window_agent) reporter: Option<crate::window_agent::outcome::Reporter>,
    pick: Pick,
    before: String,
    after: String,
    literal: String,
    undo: bool,
}

impl PrefixEdit {
    pub fn propose(
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
        name: &str,
        before: &str,
        prefix: &str,
    ) -> Result<Self, CaptureError> {
        let pick = Pick::check(ws, saved, grant, name, before)?;
        let after = rewrite(before, prefix)?;
        Ok(Self {
            reporter: None,
            pick,
            before: before.into(),
            after,
            literal: prefix.into(),
            undo: false,
        })
    }

    pub fn name(&self) -> &str {
        &self.pick.name
    }

    pub fn owner(&self) -> &str {
        &self.pick.owner
    }

    pub fn revision(&self) -> &str {
        &self.pick.revision
    }

    pub fn target(&self) -> &SemanticAction {
        &self.pick.target
    }

    pub fn before(&self) -> &str {
        &self.before
    }

    pub fn after(&self) -> &str {
        &self.after
    }

    pub fn prefix(&self) -> Option<&str> {
        (!self.undo).then_some(&self.literal)
    }

    /// Dropping a queued proposal declines it. Use these alternatives for
    /// a failed baseline check or replacement by a different proposal.
    pub fn conflict(self) {
        if let Some(reporter) = self.reporter {
            reporter.conflict();
        }
    }

    pub fn superseded(self) {
        if let Some(reporter) = self.reporter {
            reporter.superseded();
        }
    }

    /// Host only, after successful publication of this exact candidate.
    pub fn written(mut self) -> Option<WrittenPrefix> {
        let report = self.reporter.take()?.written();
        Some(WrittenPrefix { edit: self, report })
    }

    /// Resolve the same draw and all loaded peers under independent grants.
    pub fn capture<'a>(
        &'a self,
        ws: &Workspace,
        grants: &[CaptureGrant<'a>],
    ) -> Result<PrefixCaptures<'a>, CaptureError> {
        let consumers =
            ws.component_consumers(self.name(), self.owner(), self.revision(), grants)?;
        let mut draws = Vec::with_capacity(consumers.len());
        for (grant, revision) in consumers {
            let capture = ws.capture_component(grant.owner, &revision, grant)?;
            draws.push((capture, grant));
        }
        Ok(PrefixCaptures { edit: self, draws })
    }
}

/// A write receipt alone says nothing about what the running window loaded.
pub struct WrittenPrefix {
    edit: PrefixEdit,
    report: crate::window_agent::outcome::Written,
}

impl WrittenPrefix {
    /// A host-observed failure loading the published source.
    pub fn load_failed(self) {
        self.report.failed();
    }

    /// Verify the new draw, every current consumer, and the exact loaded
    /// path and candidate bytes before reporting success.
    pub fn loaded(
        self,
        ws: &Workspace,
        grants: &[CaptureGrant<'_>],
    ) -> Result<crate::window_agent::Loaded, CaptureError> {
        let edit = self.edit;
        let grant = grants
            .iter()
            .find(|g| g.owner == edit.owner())
            .ok_or(CaptureError::Denied)?;
        let revision = ws.component_revision(edit.owner(), *grant)?;
        if revision == edit.revision() {
            return Err(CaptureError::Stale);
        }
        let consumers = ws.component_consumers(edit.name(), edit.owner(), &revision, grants)?;
        let draws = consumers
            .into_iter()
            .map(|(grant, rev)| Ok((ws.capture_component(grant.owner, &rev, grant)?, grant)))
            .collect::<Result<Vec<_>, CaptureError>>()?;
        let evidence = draws
            .iter()
            .map(|(draw, grant)| (draw, *grant))
            .collect::<Vec<_>>();
        match ws.checked_component_path(edit.name(), edit.after(), &evidence) {
            Ok(path) if path == edit.pick.path => {},
            Ok(_) | Err(CaptureError::Stale) => {
                self.report.displaced(revision);
                return Err(CaptureError::Stale);
            },
            Err(error) => return Err(error),
        }
        Ok(self.report.loaded(revision))
    }
}

/// Issued only on host approval. This is permission to request a new review,
/// never permission to publish. The host retains it only after commit succeeds.
pub struct PrefixUndo {
    pick: Box<Pick>,
    original: String,
    applied: String,
    literal: String,
}

impl PrefixUndo {
    pub fn name(&self) -> &str {
        &self.pick.name
    }

    pub fn source(&self) -> &str {
        &self.applied
    }

    pub fn propose(
        &self,
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
    ) -> Result<PrefixEdit, CaptureError> {
        let pick = Pick::check(ws, saved, grant, self.name(), self.source())?;
        if pick.owner != self.pick.owner
            || pick.target != self.pick.target
            || pick.path != self.pick.path
        {
            return Err(CaptureError::Denied);
        }
        if pick.revision == self.pick.revision {
            return Err(CaptureError::Stale);
        }
        Ok(PrefixEdit {
            reporter: None,
            pick,
            before: self.applied.clone(),
            after: self.original.clone(),
            literal: self.literal.clone(),
            undo: true,
        })
    }
}

pub struct PrefixCaptures<'a> {
    edit: &'a PrefixEdit,
    draws: Vec<(ComponentCapture, CaptureGrant<'a>)>,
}

impl PrefixCaptures<'_> {
    /// Synchronous convenience for headless hosts.
    pub fn preview(&self, ws: &Workspace) -> Result<PrefixPreview<'_>, CaptureError> {
        let (pending, job) = self.prepare(ws)?;
        pending.finish(job.run()?)
    }

    /// Freeze all approved consumers. Keep the pending review on the host
    /// and run both isolated VMs and tree comparisons on a worker.
    pub fn prepare(&self, ws: &Workspace) -> Result<(PendingPrefix<'_>, PrefixJob), CaptureError> {
        let edit = self.edit;
        let evidence: Vec<_> = self
            .draws
            .iter()
            .map(|(draw, grant)| (draw, *grant))
            .collect();
        let review = ComponentReview::new(edit.name(), edit.before(), edit.after())?;
        let replay =
            ws.prepare_component_change(edit.name(), edit.before(), edit.after(), &evidence)?;
        let picked = evidence
            .iter()
            .position(|(draw, _)| draw.owner() == edit.owner())
            .ok_or(CaptureError::Denied)?;
        let ticket = Arc::new(());
        let job = PrefixJob {
            ticket: ticket.clone(),
            replay,
            picked,
            rule: Rule {
                target: edit.target().clone(),
                line: edit.pick.line,
                literal: edit.literal.clone(),
                undo: edit.undo,
            },
        };
        Ok((
            PendingPrefix {
                ticket,
                edit,
                review,
                evidence,
            },
            job,
        ))
    }
}

/// Stay on the host. No patch can be approved until the matching job passes.
pub struct PendingPrefix<'a> {
    ticket: Arc<()>,
    edit: &'a PrefixEdit,
    review: ComponentReview<'a>,
    evidence: Vec<(&'a ComponentCapture, CaptureGrant<'a>)>,
}

pub struct PrefixJob {
    ticket: Arc<()>,
    replay: ComponentReplay,
    picked: usize,
    rule: Rule,
}

pub struct CheckedPrefix {
    ticket: Arc<()>,
    views: Vec<Node>,
}

impl PrefixJob {
    pub fn run(self) -> Result<CheckedPrefix, CaptureError> {
        let pairs = self.replay.run()?;
        let mut views = Vec::with_capacity(pairs.len());
        for (index, (mut old, new)) in pairs.into_iter().enumerate() {
            let changed = self.rule.normalize(&mut old, &new, Row::Private);
            if old != new || (index == self.picked && changed != 1) {
                return Err(CaptureError::Unsupported);
            }
            views.push(new);
        }
        Ok(CheckedPrefix {
            ticket: self.ticket,
            views,
        })
    }
}

impl<'a> PendingPrefix<'a> {
    /// Approval still rechecks every original consumer and the disk bytes.
    pub fn finish(self, checked: CheckedPrefix) -> Result<PrefixPreview<'a>, CaptureError> {
        if !Arc::ptr_eq(&self.ticket, &checked.ticket) {
            return Err(CaptureError::Stale);
        }
        Ok(PrefixPreview {
            edit: self.edit,
            review: self.review.bind(self.evidence, checked.views),
        })
    }
}

pub struct PrefixPreview<'a> {
    edit: &'a PrefixEdit,
    review: ComponentPreview<'a, 'a>,
}

impl PrefixPreview<'_> {
    pub fn view(&self, owner: &str) -> Option<&Node> {
        self.review.view(owner)
    }

    /// Approve the exact preview against the current workspace and fresh
    /// host-supplied disk bytes. Publication still requires commit_reviewed.
    pub fn approve(
        self,
        ws: &Workspace,
        current_source: &str,
    ) -> Result<(ApprovedPatch, Option<PrefixUndo>), CaptureError> {
        let patch = self.review.approve(ws, current_source)?;
        if patch.source.as_ref() != Some(&self.edit.pick.path) {
            return Err(CaptureError::Stale);
        }
        let undo = (!self.edit.undo).then(|| PrefixUndo {
            pick: Box::new(self.edit.pick.clone()),
            original: self.edit.before.clone(),
            applied: self.edit.after.clone(),
            literal: self.edit.literal.clone(),
        });
        Ok((patch, undo))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Private,
    Picked,
    OtherPublic,
}

struct Rule {
    line: u32,
    target: SemanticAction,
    literal: String,
    undo: bool,
}

impl Rule {
    // Normalize a disposable copy only for exact prefix changes at the
    // recorded text site. Private rows use that site without public metadata.
    // Whole-node equality above protects actions, messages and every other field.
    fn normalize(&self, old: &mut Node, new: &Node, row: Row) -> usize {
        let row = match old.semantic_action() {
            Some(target) if target == &self.target => Row::Picked,
            Some(_) => Row::OtherPublic,
            None => row,
        };
        match (old, new) {
            (Node::Overlay(a), Node::Overlay(b)) => self.normalize(&mut a.content, &b.content, row),
            (Node::Stack(a), _)
                if a.action.is_some()
                    || a.extras
                        .declaration
                        .as_ref()
                        .is_some_and(|rule| rule.enabled) =>
            {
                0
            },
            (Node::Stack(a), Node::Stack(b)) => a
                .children
                .iter_mut()
                .zip(&b.children)
                .map(|(x, y)| self.normalize(x, y, row))
                .sum(),
            (Node::Text(a), Node::Text(b)) if a.look.line == Some(self.line) => {
                let tagged = a.reason_display == Some(ReasonDisplay::DisabledReasonPrefix);
                if row != Row::Private && !tagged {
                    return 0;
                }
                let (plain, decorated) = if self.undo {
                    (&b.text, &a.text)
                } else {
                    (&a.text, &b.text)
                };
                if plain.is_empty() || decorated.strip_prefix(&self.literal) != Some(plain.as_str())
                {
                    return 0;
                }
                a.text.clone_from(&b.text);
                usize::from(row == Row::Picked)
            },
            _ => 0,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
