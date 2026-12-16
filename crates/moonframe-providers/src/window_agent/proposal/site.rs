//! Shared review, replay and undo for one picked presentation edit.
//! A queued request carries no write authority. Keep all source, trees and
//! the undo capability on the host side of the protocol.
mod grant;
pub use grant::{SiteField, SiteGrant};
use {
    crate::window_agent::proposal::{
        ApprovedPatch,
        module::{ComponentPreview, ComponentReview},
        prefix,
    },
    moonframe_core::{
        CaptureError, CaptureGrant, ComponentCapture, ComponentReplay, Node, ReasonDisplay,
        SemanticAction, Workspace,
    },
    std::{path::PathBuf, sync::Arc},
};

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
        site_line: Option<u32>,
    ) -> Result<Self, CaptureError> {
        let target = saved.picked_action().ok_or(CaptureError::Denied)?;
        saved.check_picked_component(ws, grant, name, before, saved.revision(), target)?;
        let line = match site_line {
            Some(line) => line,
            None => prefix::reason_line(ws, saved)?,
        };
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

#[derive(Clone)]
enum Change {
    Prefix(String),
    Literal {
        site: String,
        field: SiteField,
        original: String,
        replacement: String,
    },
}

/// Exact, unapproved candidate for the trusted host. No path or code comes
/// from the client. The name and baseline are an independent host policy.
pub struct SiteEdit {
    pub(in crate::window_agent) reporter: Option<crate::window_agent::outcome::Reporter>,
    pick: Pick,
    before: String,
    after: String,
    change: Change,
    undo: bool,
}

impl SiteEdit {
    /// Original disabled-reason policy. Named sites use a SiteGrant instead.
    pub fn propose(
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
        name: &str,
        before: &str,
        prefix: &str,
    ) -> Result<Self, CaptureError> {
        let pick = Pick::check(ws, saved, grant, name, before, None)?;
        let after = prefix::rewrite(before, prefix)?;
        Ok(Self {
            reporter: None,
            pick,
            before: before.into(),
            after,
            change: Change::Prefix(prefix.into()),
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
        match &self.change {
            Change::Prefix(literal) if !self.undo => Some(literal),
            _ => None,
        }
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
    pub fn written(mut self) -> Option<WrittenSite> {
        let report = self.reporter.take()?.written();
        Some(WrittenSite { edit: self, report })
    }

    /// Resolve the same draw and all loaded peers under independent grants.
    pub fn capture<'a>(
        &'a self,
        ws: &Workspace,
        grants: &[CaptureGrant<'a>],
    ) -> Result<SiteCaptures<'a>, CaptureError> {
        let consumers =
            ws.component_consumers(self.name(), self.owner(), self.revision(), grants)?;
        let mut draws = Vec::with_capacity(consumers.len());
        for (grant, revision) in consumers {
            let capture = ws.capture_component(grant.owner, &revision, grant)?;
            draws.push((capture, grant));
        }
        Ok(SiteCaptures { edit: self, draws })
    }
}

/// A write receipt alone says nothing about what the running window loaded.
pub struct WrittenSite {
    edit: SiteEdit,
    report: crate::window_agent::outcome::Written,
}

impl WrittenSite {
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
pub struct SiteUndo {
    pick: Box<Pick>,
    original: String,
    applied: String,
    change: Change,
}

impl SiteUndo {
    pub(in crate::window_agent) fn site(&self) -> Option<(&str, SiteField)> {
        match &self.change {
            Change::Literal { site, field, .. } => Some((site, *field)),
            Change::Prefix(_) => None,
        }
    }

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
    ) -> Result<SiteEdit, CaptureError> {
        let line = match self.change {
            Change::Prefix(_) => None,
            Change::Literal { .. } => Some(self.pick.line),
        };
        let pick = Pick::check(ws, saved, grant, self.name(), self.source(), line)?;
        if pick.owner != self.pick.owner
            || pick.target != self.pick.target
            || pick.path != self.pick.path
        {
            return Err(CaptureError::Denied);
        }
        if pick.revision == self.pick.revision {
            return Err(CaptureError::Stale);
        }
        Ok(SiteEdit {
            reporter: None,
            pick,
            before: self.applied.clone(),
            after: self.original.clone(),
            change: self.change.clone(),
            undo: true,
        })
    }
}

pub struct SiteCaptures<'a> {
    edit: &'a SiteEdit,
    draws: Vec<(ComponentCapture, CaptureGrant<'a>)>,
}

impl SiteCaptures<'_> {
    /// Synchronous convenience for headless hosts.
    pub fn preview(&self, ws: &Workspace) -> Result<SitePreview<'_>, CaptureError> {
        let (pending, job) = self.prepare(ws)?;
        pending.finish(job.run()?)
    }

    /// Freeze all approved consumers. Keep the pending review on the host
    /// and run both isolated VMs and tree comparisons on a worker.
    pub fn prepare(&self, ws: &Workspace) -> Result<(PendingSite<'_>, SiteJob), CaptureError> {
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
        let job = SiteJob {
            ticket: ticket.clone(),
            replay,
            picked,
            rule: Rule {
                target: edit.target().clone(),
                line: edit.pick.line,
                change: edit.change.clone(),
                undo: edit.undo,
            },
        };
        Ok((
            PendingSite {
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
pub struct PendingSite<'a> {
    ticket: Arc<()>,
    edit: &'a SiteEdit,
    review: ComponentReview<'a>,
    evidence: Vec<(&'a ComponentCapture, CaptureGrant<'a>)>,
}

pub struct SiteJob {
    ticket: Arc<()>,
    replay: ComponentReplay,
    picked: usize,
    rule: Rule,
}

pub struct CheckedSite {
    ticket: Arc<()>,
    views: Vec<Node>,
}

impl SiteJob {
    pub fn run(self) -> Result<CheckedSite, CaptureError> {
        let pairs = self.replay.run()?;
        let mut views = Vec::with_capacity(pairs.len());
        for (index, (mut old, new)) in pairs.into_iter().enumerate() {
            let changed = self.rule.normalize(&mut old, &new, Row::Private);
            if old != new
                || (index == self.picked && changed != 1)
                || (matches!(self.rule.change, Change::Literal { .. }) && changed > 1)
            {
                return Err(CaptureError::Unsupported);
            }
            views.push(new);
        }
        Ok(CheckedSite {
            ticket: self.ticket,
            views,
        })
    }
}

impl<'a> PendingSite<'a> {
    /// Approval still rechecks every original consumer and the disk bytes.
    pub fn finish(self, checked: CheckedSite) -> Result<SitePreview<'a>, CaptureError> {
        if !Arc::ptr_eq(&self.ticket, &checked.ticket) {
            return Err(CaptureError::Stale);
        }
        Ok(SitePreview {
            edit: self.edit,
            review: self.review.bind(self.evidence, checked.views),
        })
    }
}

pub struct SitePreview<'a> {
    edit: &'a SiteEdit,
    review: ComponentPreview<'a, 'a>,
}

impl SitePreview<'_> {
    pub fn view(&self, owner: &str) -> Option<&Node> {
        self.review.view(owner)
    }

    /// Approve the exact preview against the current workspace and fresh
    /// host-supplied disk bytes. Publication still requires commit_reviewed.
    pub fn approve(
        self,
        ws: &Workspace,
        current_source: &str,
    ) -> Result<(ApprovedPatch, Option<SiteUndo>), CaptureError> {
        let patch = self.review.approve(ws, current_source)?;
        if patch.source.as_ref() != Some(&self.edit.pick.path) {
            return Err(CaptureError::Stale);
        }
        let undo = (!self.edit.undo).then(|| SiteUndo {
            pick: Box::new(self.edit.pick.clone()),
            original: self.edit.before.clone(),
            applied: self.edit.after.clone(),
            change: self.edit.change.clone(),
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
    change: Change,
    undo: bool,
}

impl Rule {
    // Normalize a disposable copy only at the approved text site. Only
    // the original prefix policy permits changes on private rows.
    // Whole-node equality above protects actions, messages and every other field.
    fn normalize(&self, old: &mut Node, new: &Node, row: Row) -> usize {
        let row = match old.semantic_action() {
            Some(target) if target == &self.target => Row::Picked,
            Some(_) => Row::OtherPublic,
            None if matches!(self.change, Change::Literal { .. })
                && matches!(&*old, Node::Stack(a) if a.action.is_some() || a.extras.declaration.is_some()) =>
            {
                Row::Private
            },
            None => row,
        };
        match (old, new) {
            (Node::Overlay(a), Node::Overlay(b)) => self.normalize(&mut a.content, &b.content, row),
            (Node::Stack(a), _)
                if matches!(self.change, Change::Prefix(_))
                    && (a.action.is_some()
                        || a.extras
                            .declaration
                            .as_ref()
                            .is_some_and(|rule| rule.enabled)) =>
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
                let literal = match &self.change {
                    Change::Literal {
                        field,
                        original,
                        replacement,
                        ..
                    } => {
                        if row != Row::Picked {
                            return 0;
                        }
                        let (from, to) = if self.undo {
                            (replacement, original)
                        } else {
                            (original, replacement)
                        };
                        match field {
                            SiteField::Label if &a.text == from && &b.text == to => {
                                a.text.clone_from(&b.text)
                            },
                            SiteField::Weight
                                if a.weight.map(|w| w.name()) == Some(from.as_str())
                                    && b.weight.map(|w| w.name()) == Some(to.as_str()) =>
                            {
                                a.weight = b.weight
                            },
                            _ => return 0,
                        }
                        return 1;
                    },
                    Change::Prefix(literal) => literal,
                };
                let tagged = a.reason_display == Some(ReasonDisplay::DisabledReasonPrefix);
                if row != Row::Private && !tagged {
                    return 0;
                }
                let (plain, decorated) = if self.undo {
                    (&b.text, &a.text)
                } else {
                    (&a.text, &b.text)
                };
                if plain.is_empty() || decorated.strip_prefix(literal) != Some(plain.as_str()) {
                    return 0;
                }
                a.text.clone_from(&b.text);
                usize::from(row == Row::Picked)
            },
            _ => 0,
        }
    }
}
