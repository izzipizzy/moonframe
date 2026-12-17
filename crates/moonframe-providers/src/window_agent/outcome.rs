//! One private receipt per session. No lookup by window, owner or source.
//! At most three host events: write, load, draw. Nothing wakes the UI.
use {
    crate::window_agent::{State, error},
    moonframe_core::{CaptureError, CaptureGrant, Workspace},
    serde_json::{Value, json},
    std::{
        hash::{BuildHasher, RandomState},
        sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
};

/// Public metadata copied from the same offer as the exact candidate.
#[derive(serde::Serialize)]
pub(super) struct Confirmation {
    pub(super) site: String,
    pub(super) change: String,
    pub(super) intent: String,
}

pub(super) struct Receipt {
    confirmation: Option<Box<Confirmation>>,
    proposal: String,
    revision: String,
    events: Receiver<Event>,
    latest: Event,
}

enum Event {
    Queued,
    Denied,
    Conflict,
    Superseded,
    Displaced(String),
    Written,
    Failed,
    Loaded(String),
    Drawn(String),
}

pub(super) struct Reporter(SyncSender<Event>);
pub(super) struct Written(SyncSender<Event>);
pub struct Loaded {
    sender: SyncSender<Event>,
    revision: String,
}

impl Receipt {
    pub(super) fn new(
        revision: &str,
        before: &str,
        after: &str,
        confirmation: Option<Confirmation>,
    ) -> (Self, Reporter) {
        let (send, events) = mpsc::sync_channel(3);
        // Opaque correlation only. Authority is the private connection and
        // exact bytes stay in the host's proposal, never a client hash.
        let id = RandomState::new().hash_one((revision, before, after));
        (
            Self {
                confirmation: confirmation.map(Box::new),
                proposal: format!("{id:016x}"),
                revision: revision.to_owned(),
                events,
                latest: Event::Queued,
            },
            Reporter(send),
        )
    }

    pub(super) fn ack(&self) -> Value {
        json!({"proposed":true,"proposal":self.proposal,"revision":self.revision})
    }

    pub(super) fn describe(reply: &mut Value) {
        if let Some(requests) = reply["requests"].as_array_mut() {
            requests.push(json!({"method":"outcome","proposal":"string","revision":"string"}));
        }
        reply["outcome"] = json!({
            "requires":"Same connection, proposal and original revision from the queue reply.",
            "states":["queued","denied","conflict","superseded","written","load_failed","loaded"],
            "draw":["unobserved","observed"],
            "presentation":"unsupported"
        });
    }

    pub(super) fn read(
        &mut self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        state: &State,
        input: &Value,
    ) -> Value {
        let State::Ready(saved) = state else {
            return error("stale");
        };
        if input["proposal"] != self.proposal
            || input["revision"] != self.revision
            || saved.revision() != self.revision
        {
            return error("stale");
        }
        loop {
            match self.events.try_recv() {
                Ok(event) => self.latest = event,
                Err(TryRecvError::Disconnected) if matches!(self.latest, Event::Queued) => {
                    self.latest = Event::Denied;
                    break;
                },
                Err(_) => break,
            }
        }
        // A failed load can leave the original slot broken. A replacement
        // mount fails the lifetime check before core reports Broken.
        let broken = match saved.check_owner(ws, grant) {
            Ok(()) => false,
            Err(CaptureError::Broken) if matches!(self.latest, Event::Failed) => true,
            Err(_) => return error("stale"),
        };
        let (status, written, loaded) = match &self.latest {
            Event::Queued => ("queued", false, None),
            Event::Denied => ("denied", false, None),
            Event::Conflict => ("conflict", false, None),
            Event::Superseded => ("superseded", false, None),
            Event::Displaced(_) => ("superseded", true, None),
            Event::Written => ("written", true, None),
            Event::Failed => ("load_failed", true, None),
            Event::Loaded(rev) | Event::Drawn(rev) => ("loaded", true, Some(rev.as_str())),
        };
        let expected = match &self.latest {
            Event::Displaced(revision) => revision.as_str(),
            _ => loaded.unwrap_or(&self.revision),
        };
        if !broken && ws.component_revision(grant.owner, grant).as_deref() != Ok(expected) {
            return error("stale");
        }
        let mut reply = json!({"proposal":self.proposal,"revision":self.revision,"state":status,
            "written":written,"loaded_revision":loaded,
            "draw":if matches!(self.latest, Event::Drawn(_)) {"observed"} else {"unobserved"},
            "presentation":"unsupported"});
        if loaded.is_some()
            && let Some(confirmation) = &self.confirmation
        {
            reply["confirmation"] = json!(confirmation);
        }
        reply
    }
}

impl Reporter {
    pub(super) fn conflict(self) {
        let _ = self.0.try_send(Event::Conflict);
    }

    pub(super) fn superseded(self) {
        let _ = self.0.try_send(Event::Superseded);
    }

    pub(super) fn written(self) -> Written {
        let _ = self.0.try_send(Event::Written);
        Written(self.0)
    }
}

impl Written {
    pub(super) fn displaced(self, revision: String) {
        let _ = self.0.try_send(Event::Displaced(revision));
    }

    pub(super) fn failed(self) {
        let _ = self.0.try_send(Event::Failed);
    }

    pub(super) fn loaded(self, revision: String) -> Loaded {
        let _ = self.0.try_send(Event::Loaded(revision.clone()));
        Loaded {
            sender: self.0,
            revision,
        }
    }
}

impl Loaded {
    /// Host attestation after checking the changed renderer output. This
    /// never asserts that a frame reached a display.
    pub fn drawn(self) {
        let _ = self.sender.try_send(Event::Drawn(self.revision));
    }
}

pub(super) fn valid(input: &Value) -> bool {
    input["method"] == "outcome"
        && input.as_object().is_some_and(|o| o.len() == 3)
        && input["proposal"].is_string()
        && input["revision"].is_string()
}
