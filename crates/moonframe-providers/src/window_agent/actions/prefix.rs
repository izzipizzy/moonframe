//! A single suggestion for the host. No approval or source travels over the wire.
use {
    crate::window_agent::{
        State, WindowAgent,
        actions::Actions,
        error,
        proposal::{
            prefix::valid_prefix,
            site::{SiteEdit, SiteField, SiteGrant, SiteUndo},
            threshold::{ThresholdEdit, ThresholdMode},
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

pub(super) enum Offer {
    Site(SiteOffer),
    Threshold(ThresholdMode, SyncSender<ThresholdEdit>),
}

pub(super) struct SiteOffer {
    policy: Policy,
    sender: SyncSender<SiteEdit>,
}

impl WindowAgent {
    /// Grant one numeric layout proposal. As for literal sites, the host
    /// independently grants discovery and inspection, replay and publication.
    #[must_use]
    pub fn with_threshold_proposals(
        mut self,
        mode: ThresholdMode,
    ) -> (Self, Receiver<ThresholdEdit>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        if matches!(*self.state.borrow(), State::New) {
            self.actions.get_or_insert_with(Default::default).offer =
                Some(Box::new(Offer::Threshold(mode, sender)));
        }
        (self, receiver)
    }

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
            actions.offer = Some(Box::new(Offer::Site(SiteOffer { policy, sender })));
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
                actions.offer = Some(Box::new(Offer::Site(SiteOffer { policy, sender })));
            }
        }
        (self, receiver)
    }
}

impl Offer {
    pub(super) fn method(&self) -> &'static str {
        match self {
            Self::Threshold(ThresholdMode::Apply(_), _) => SITE,
            Self::Threshold(ThresholdMode::Undo(_), _) => SITE_UNDO,
            Self::Site(site) => match &site.policy {
                Policy::Site(_) => SITE,
                Policy::Undo(undo) if undo.site().is_some() => SITE_UNDO,
                Policy::Apply { .. } => APPLY,
                Policy::Undo(_) => UNDO,
            },
        }
    }

    pub(super) fn describe(&self, reply: &mut Value) {
        let method = self.method();
        let mut request = json!({"method":method,"owner":"string","action":"string","id":"string","revision":"string"});
        let offer = match self {
            Self::Site(offer) => offer,
            Self::Threshold(mode, _) => {
                reply["edit_site"] = mode.describe(method);
                if method == SITE {
                    request["change"] = json!("string");
                    reply["outcome"]["confirmation"] =
                        json!("Match site, change and intent on verified load.");
                }
                if let Some(requests) = reply["requests"].as_array_mut() {
                    requests.push(request);
                }
                return;
            },
        };
        if matches!(method, SITE | SITE_UNDO) {
            let (mode, site, field) = match &offer.policy {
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
            if let Policy::Site(site) = &offer.policy {
                description["choices"] = json!(site.choices.keys().collect::<Vec<_>>());
                if let Some(intents) = site.intents() {
                    description["intents"] = json!(intents);
                    reply["outcome"]["confirmation"] = json!(
                        "On verified load only, match site, change and intent against this offer. Draw and presentation are separate."
                    );
                }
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
        let queued = match offer.as_ref() {
            Offer::Threshold(mode, sender) => mode.queue(ws, saved, grant, change, sender),
            Offer::Site(site) => site.queue(ws, saved, grant, change),
        };
        let (receipt, sent) = match queued {
            Ok(result) => result,
            Err(reason) => return error(reason.code()),
        };
        self.offer = None;
        if !sent {
            return error("revoked");
        }
        let reply = receipt.ack();
        self.receipt = Some(receipt);
        reply
    }
}

impl SiteOffer {
    fn queue(
        &self,
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
        change: Option<&str>,
    ) -> Result<(crate::window_agent::outcome::Receipt, bool), moonframe_core::CaptureError> {
        // The candidate builder independently checks the loaded source,
        // picked component identity and the applicable display policy.
        let candidate = match (&self.policy, change) {
            (Policy::Site(site), Some(choice)) => site.propose(ws, saved, grant, choice),
            (Policy::Apply { name, before }, Some(text)) if valid_prefix(text) => {
                SiteEdit::propose(ws, saved, grant, name, before, text)
            },
            (Policy::Undo(undo), None) => undo.propose(ws, saved, grant),
            _ => return Err(moonframe_core::CaptureError::Unsupported),
        };
        let mut edit = candidate?;
        let confirmation = match (&self.policy, change) {
            (Policy::Site(site), Some(choice)) => site.confirmation(choice),
            _ => None,
        };
        let (receipt, reporter) = crate::window_agent::outcome::Receipt::new(
            saved.revision(),
            edit.before(),
            edit.after(),
            confirmation,
        );
        edit.reporter = Some(reporter);
        Ok((receipt, self.sender.try_send(edit).is_ok()))
    }
}
