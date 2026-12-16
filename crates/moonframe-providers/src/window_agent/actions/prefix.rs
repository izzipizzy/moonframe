//! A single suggestion for the host. No approval or source travels over the wire.
use {
    crate::window_agent::{
        State, WindowAgent,
        actions::Actions,
        error,
        proposal::{
            prefix::valid_prefix,
            site::{SiteEdit, SiteField, SiteGrant, SiteUndo},
        },
    },
    moonframe_core::{CaptureGrant, ComponentCapture, MAX_SOURCE, SemanticAction, Workspace},
    serde_json::{Value, json},
    std::sync::mpsc::{self, Receiver, SyncSender},
};

pub(super) const APPLY: &str = "propose_prefix";
pub(super) const SITE: &str = "propose_site";
pub(super) const SITE_UNDO: &str = "propose_site_undo";
pub(super) const UNDO: &str = "propose_prefix_undo";

/// The host allows one direction per pick. Undo requires a prior host decision.
pub enum PrefixMode {
    Apply,
    Undo(SiteUndo),
}

/// One independently authorized site or a record retained by the host
/// after an earlier publication. Installation still needs both read grants.
pub enum SiteMode {
    Apply(SiteGrant),
    Undo(SiteUndo),
}

enum Policy {
    Site(SiteGrant),
    Apply { name: String, before: String },
    Undo(SiteUndo),
}

pub(super) struct Offer {
    policy: Policy,
    sender: SyncSender<SiteEdit>,
}

impl WindowAgent {
    /// Replaces any previous source offer. No client can choose a file,
    /// byte offset, target or replacement text.
    #[must_use]
    pub fn with_site_proposals(mut self, mode: SiteMode) -> (Self, Receiver<SiteEdit>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        if matches!(*self.state.borrow(), State::New) {
            let actions = self.actions.get_or_insert_with(Default::default);
            actions.offer = None;
            let policy = match mode {
                SiteMode::Apply(site) => Policy::Site(site),
                SiteMode::Undo(undo) if undo.site().is_some() => Policy::Undo(undo),
                SiteMode::Undo(_) => return (self, receiver),
            };
            actions.offer = Some(Box::new(Offer { policy, sender }));
        }
        (self, receiver)
    }

    /// Authorize one proposal for a trusted component and exact source.
    /// Also grant action discovery and inspection before installation.
    /// Only the host may preview and approve a queued edit. Invalid or
    /// late configuration returns a disconnected receiver.
    #[must_use]
    pub fn with_prefix_proposals(
        mut self,
        name: &str,
        before: &str,
        mode: PrefixMode,
    ) -> (Self, Receiver<SiteEdit>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        if matches!(*self.state.borrow(), State::New) {
            let actions = self.actions.get_or_insert_with(Default::default);
            actions.offer = None;
            if !name.is_empty() && !before.is_empty() && before.len() <= MAX_SOURCE {
                let policy = match mode {
                    PrefixMode::Apply => Policy::Apply {
                        name: name.into(),
                        before: before.into(),
                    },
                    PrefixMode::Undo(undo)
                        if undo.site().is_none()
                            && undo.name() == name
                            && undo.source() == before =>
                    {
                        Policy::Undo(undo)
                    },
                    PrefixMode::Undo(_) => return (self, receiver),
                };
                actions.offer = Some(Box::new(Offer { policy, sender }));
            }
        }
        (self, receiver)
    }
}

impl Offer {
    pub(super) fn method(&self) -> &'static str {
        match &self.policy {
            Policy::Site(_) => SITE,
            Policy::Undo(undo) if undo.site().is_some() => SITE_UNDO,
            Policy::Apply { .. } => APPLY,
            Policy::Undo(_) => UNDO,
        }
    }

    pub(super) fn describe(&self, reply: &mut Value) {
        let method = self.method();
        let mut request = json!({"method":method,"owner":"string","action":"string","id":"string","revision":"string"});
        if matches!(method, SITE | SITE_UNDO) {
            let (mode, site, field) = match &self.policy {
                Policy::Site(site) => {
                    request["change"] = json!("string");
                    ("apply", site.site.as_str(), site.field)
                },
                Policy::Undo(undo) => {
                    let Some((site, field)) = undo.site() else {
                        return;
                    };
                    ("undo", site, field)
                },
                Policy::Apply { .. } => return,
            };
            let field = match field {
                SiteField::Label => "label",
                SiteField::Weight => "weight",
            };
            let mut description = json!({"method":method, "mode":mode, "site":site, "field":field});
            if let Policy::Site(site) = &self.policy {
                description["choices"] = json!(site.choices.keys().collect::<Vec<_>>());
            }
            if let Some(requests) = reply["requests"].as_array_mut() {
                requests.push(request);
            }
            reply["edit_site"] = description;
            return;
        }
        let mut description = json!({
            "method":method,
            "mode": if method == APPLY { "apply" } else { "undo" },
            "intent":"Change the displayed prefix of nonempty disabled reasons across this component.",
            "requires":"Current picked disabled action with declared.reason_display.key disabled_reason_prefix. Host preview and approval are separate.",
            "returns":"One queued proposal. No source change."
        });
        if method == APPLY {
            request["prefix"] = json!("string");
            description["constraints"] = json!(
                "1 to 48 ASCII letters, digits, spaces, colons or hyphens including at least one letter."
            );
        } else {
            description["constraints"] =
                json!("Restore only the previous host-approved edit. No prefix argument.");
        }
        if let Some(requests) = reply["requests"].as_array_mut() {
            requests.push(request);
        }
        reply["disabled_reason_prefix"] = description;
    }
}

impl Actions {
    pub(super) fn request_site(
        &mut self,
        ws: &Workspace,
        grant: CaptureGrant<'_>,
        saved: &ComponentCapture,
        target: &SemanticAction,
        revision: &str,
        change: Option<&str>,
    ) -> Value {
        let Some(offer) = &self.offer else {
            return error("unauthorized");
        };
        if revision != saved.revision()
            || ws.component_revision(grant.owner, grant).as_deref() != Ok(revision)
        {
            return error("stale");
        }
        if saved.picked_action() != Some(target) {
            return error("denied");
        }
        match ws.query_action(grant.owner, self.scope(), target) {
            Err(reason) => return error(reason.code()),
            Ok(snapshot) if matches!(offer.method(), APPLY | UNDO) && !snapshot.item.disabled => {
                return error("denied");
            },
            Ok(_) => {},
        }
        // The candidate builder independently checks the loaded source,
        // picked component identity and the applicable display policy.
        let candidate = match (&offer.policy, change) {
            (Policy::Site(site), Some(choice)) => site.propose(ws, saved, grant, choice),
            (Policy::Apply { name, before }, Some(text)) if valid_prefix(text) => {
                SiteEdit::propose(ws, saved, grant, name, before, text)
            },
            (Policy::Undo(undo), None) => undo.propose(ws, saved, grant),
            _ => return error("unsupported"),
        };
        let mut edit = match candidate {
            Ok(edit) => edit,
            Err(reason) => return error(reason.code()),
        };
        let (receipt, reporter) =
            crate::window_agent::outcome::Receipt::new(revision, edit.before(), edit.after());
        edit.reporter = Some(reporter);
        let sent = offer.sender.try_send(edit);
        self.offer = None;
        match sent {
            Ok(()) => {
                let reply = receipt.ack();
                self.receipt = Some(receipt);
                reply
            },
            Err(_) => error("revoked"),
        }
    }
}
