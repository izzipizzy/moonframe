//! Split preview at the VM boundary. Only a new baseline VM runs on the
//! worker. The candidate's closures must stay on the thread that installs it.

use {
    crate::{
        CaptureError, CaptureGrant, ComponentCapture, Data, EditPreview, ListWindow, Node,
        Stylesheet, Workspace,
        component::{Library, LibrarySnapshot},
        module::{AppData, Program, Reads},
        workspace::capture::replay::Inputs,
    },
    std::{
        collections::{BTreeMap, BTreeSet},
        rc::Rc,
    },
};

struct Ticket {
    owner: String,
    lifetime: u64,
    revision: String,
    inputs: BTreeSet<String>,
    // Different requests can clamp to the same rows without a new revision.
    lists: BTreeMap<String, ListWindow>,
}

/// Private, single-use snapshot for a trusted executor. Do not log or persist.
pub struct ReplayJob {
    ticket: Ticket,
    source: String,
    library: LibrarySnapshot,
    sheet: Stylesheet,
    state: Data,
    props: Data,
    app: AppData,
    strict: bool,
}

/// Opaque worker output. No authority to install code or inspect a view.
pub struct ReplayedEdit {
    ticket: Ticket,
    view: Node,
    reads: Reads,
}

impl ComponentCapture {
    /// Freeze a module baseline. Submit the job to a bounded worker and wake
    /// the host on completion. Drop obsolete jobs or results without joining.
    pub fn prepare_edit_replay(
        &self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
    ) -> Result<ReplayJob, CaptureError> {
        self.edit_slot(ws, grant)?;
        Ok(ReplayJob {
            ticket: Ticket {
                owner: self.owner.clone(),
                lifetime: self.lifetime,
                lists: self.lists.clone(),
                revision: self.revision.clone(),
                inputs: grant.inputs.iter().map(|s| (*s).to_owned()).collect(),
            },
            source: self
                .source
                .as_deref()
                .ok_or(CaptureError::Unsupported)?
                .to_owned(),
            library: self.library.snapshot(),
            sheet: (*self.sheet).clone(),
            state: self.state.clone(),
            props: self.props.clone(),
            app: (*self.app).clone(),
            strict: self.strict,
        })
    }
}

impl ReplayJob {
    /// Run off the window thread. Uses only in-memory sources and inputs.
    pub fn run(self) -> Result<ReplayedEdit, CaptureError> {
        let library = Library::from_snapshot(self.library);
        let (view, reads) = Inputs {
            owner: &self.ticket.owner,
            state: &self.state,
            props: &self.props,
            app: &Rc::new(self.app),
            lists: &self.ticket.lists,
            strict: self.strict,
        }
        .render(Program::Mod(&self.source), &library, &self.sheet)?;
        Ok(ReplayedEdit {
            ticket: self.ticket,
            view,
            reads,
        })
    }
}

impl ReplayedEdit {
    /// Finish on the host using the current grant and separately approved
    /// complete mod sources. As with synchronous preview, allow text only.
    pub fn preview_edit(
        self,
        capture: &ComponentCapture,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        before: &str,
        after: &str,
    ) -> Result<EditPreview, CaptureError> {
        self.finish(capture, ws, grant, before, after, false)
    }

    /// As for preview_edit, with explicit approval for gaps, tone and weight.
    pub fn preview_presentation(
        self,
        capture: &ComponentCapture,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        before: &str,
        after: &str,
    ) -> Result<EditPreview, CaptureError> {
        self.finish(capture, ws, grant, before, after, true)
    }

    fn finish(
        self,
        capture: &ComponentCapture,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        before: &str,
        after: &str,
        presentation: bool,
    ) -> Result<EditPreview, CaptureError> {
        let slot = capture.edit_slot(ws, grant)?;
        if self.ticket.owner != capture.owner
            || self.ticket.lifetime != capture.lifetime
            || self.ticket.revision != capture.revision
            || self.ticket.lists != capture.lists
        {
            return Err(CaptureError::Stale);
        }
        if grant
            .inputs
            .iter()
            .any(|key| !self.ticket.inputs.contains(*key))
            || self
                .ticket
                .inputs
                .iter()
                .any(|key| !grant.inputs.contains(&key.as_str()))
        {
            return Err(CaptureError::Denied);
        }
        capture.check_sources(before, after)?;
        if self.reads != capture.reads || self.view != *capture.expected {
            return Err(CaptureError::Replay);
        }
        capture.stage_candidate(slot, after, self.view, presentation, false)
    }
}
