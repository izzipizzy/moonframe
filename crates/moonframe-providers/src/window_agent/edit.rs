//! One host-approved before/after pair. The peer can choose when to try
//! it, never the bytes, file, owner, or scope of the change.

use {
    crate::window_agent::{State, WindowAgent, actions, error, transport::Replay},
    moonframe_core::{
        CaptureError, CaptureGrant, ComponentCapture, EditPreview, EditUndo, Workspace,
    },
    serde_json::{Value, json},
    std::{collections::hash_map::RandomState, hash::BuildHasher},
};

/// Preview never changes a live draw. A host that permits apply must
/// also permit reverting that exact edit while the draw is current.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditPermission {
    Preview,
    ApplyAndUndo,
    /// Also permit staging the original source on newer serialized state.
    /// This always takes two explicit requests and never runs on disconnect.
    ApplyUndoAndRecover,
}

pub(super) struct Edit {
    permission: EditPermission,
    presentation: bool,
    stage: Stage,
}

enum Stage {
    Approved {
        before: String,
        after: String,
    },
    Previewed(Pending),
    Applied {
        undo: Box<EditUndo>,
        recovery: Option<Pending>,
    },
    Finished,
}

struct Pending {
    token: String,
    preview: Box<EditPreview>,
}

impl Pending {
    fn issue(preview: EditPreview, previous: &str, presentation: bool) -> (Self, Value) {
        let id = RandomState::new().hash_one(previous);
        let token = format!("preview-{id:016x}");
        let mut reply = json!({
            "previewed":true, "revision":token, "changed_texts":preview.changed_texts()
        });
        if presentation {
            reply["changed_layout"] = json!(preview.changed_layout());
            reply["changed_styles"] = json!(preview.changed_styles());
        }
        (
            Self {
                token,
                preview: Box::new(preview),
            },
            reply,
        )
    }
}

impl WindowAgent {
    /// Close the owning window, restoring the original draw if it is
    /// still safe to do so. Notify other windows only when this returns true.
    pub fn close(mut self, ws: &mut Workspace) -> bool {
        let Some(edit) = &mut self.edit else {
            return false;
        };
        let inputs = self.inputs.iter().map(String::as_str).collect::<Vec<_>>();
        edit.finish(ws, CaptureGrant {
            owner: &self.owner,
            inputs: &inputs,
        })
        .unwrap_or_default()
    }

    /// Trust this exact Luau module and replacement before installation.
    /// The last pair wins. Never derive either source or permission from
    /// an agent request. This grants no filesystem access.
    #[must_use]
    pub fn with_edit(
        self,
        before: impl Into<String>,
        after: impl Into<String>,
        permission: EditPermission,
    ) -> Self {
        self.approve(before.into(), after.into(), permission, false)
    }

    /// Like [Self::with_edit], also permitting supported layout and style
    /// changes for this precise source pair. The client cannot opt into this.
    #[must_use]
    pub fn with_presentation_edit(
        self,
        before: impl Into<String>,
        after: impl Into<String>,
        permission: EditPermission,
    ) -> Self {
        self.approve(before.into(), after.into(), permission, true)
    }

    fn approve(
        mut self,
        before: String,
        after: String,
        permission: EditPermission,
        presentation: bool,
    ) -> Self {
        if matches!(*self.state.borrow(), State::New) {
            self.edit = Some(Box::new(Edit {
                permission,
                presentation,
                stage: Stage::Approved { before, after },
            }));
        }
        self
    }

    /// Drain one request on the owning window. Redraw only on true.
    /// A release or disconnect attempts undo if this exact edit is still
    /// current. A later draw always wins over this cleanup.
    pub fn drain_live(&mut self, ws: &mut Workspace) -> bool {
        if self.edit.is_none() && self.actions.is_none() {
            self.drain(ws);
            return false;
        }
        let inputs = self.inputs.iter().map(String::as_str).collect::<Vec<_>>();
        let grant = CaptureGrant {
            owner: &self.owner,
            inputs: &inputs,
        };
        if self.endpoint.disconnected() {
            self.state.replace(State::Released);
            self.endpoint.drain(|_| error("disconnected"));
            self.actions = None;
            self.proposals = None;
            return self
                .edit
                .as_mut()
                .and_then(|edit| edit.finish(ws, grant))
                .unwrap_or_default();
        }
        let mut changed = false;
        let reply = self.endpoint.answer_with_replay(|input, replay| {
            let mut state = self.state.borrow_mut();
            let method = input["method"].as_str();
            if crate::window_agent::outcome::valid(&input) {
                return self
                    .actions
                    .as_mut()
                    .and_then(|a| a.receipt.as_mut())
                    .map_or_else(
                        || error("stale"),
                        |receipt| receipt.read(ws, grant, &state, &input),
                    );
            }
            if let Some(request) = actions::Request::parse(&input) {
                let Some(actions) = &mut self.actions else {
                    return error("unauthorized");
                };
                let reply = actions.request(
                    ws,
                    grant,
                    &state,
                    request,
                    self.proposals.as_deref_mut(),
                    replay,
                );
                changed = reply["dispatched"] == true;
                return reply;
            }
            if let (
                Some(edit),
                Some(op @ ("preview" | "apply" | "undo" | "preview_recovery" | "recover")),
                Some(token),
            ) = (&mut self.edit, method, input["revision"].as_str())
                && input.as_object().is_some_and(|fields| fields.len() == 2)
            {
                let State::Ready(saved) = &*state else {
                    return error("no_capture");
                };
                return match edit.perform(ws, grant, saved, op, token, replay) {
                    Ok(reply) => {
                        changed = matches!(op, "apply" | "undo" | "recover");
                        reply
                    },
                    Err(reason) => error(reason.code()),
                };
            }
            let mut answer = state.request(ws, grant, &input);
            if method == Some("describe") && answer.get("error").is_none() {
                if let Some(edit) = &self.edit {
                    edit.describe(&mut answer);
                }
                if let Some(actions) = &self.actions {
                    actions.describe(&mut answer, self.proposals.is_some());
                }
            } else if answer["released"] == true {
                self.proposals = None;
                if let Some(actions) = &mut self.actions {
                    actions.release();
                }
                if let Some(edit) = &mut self.edit
                    && let Some(restored) = edit.finish(ws, grant)
                {
                    changed = restored;
                    answer["undone"] = json!(restored);
                }
            }
            answer
        });
        // Process a queued release before a concurrent host decision.
        if let Some(proposals) = &mut self.proposals {
            proposals.finish(ws, grant, &self.state.borrow(), &self.endpoint);
        }
        reply.publish();
        changed
    }
}

impl Edit {
    fn describe(&self, answer: &mut Value) {
        answer["permission"] = json!(match self.permission {
            EditPermission::Preview => "preview",
            EditPermission::ApplyAndUndo => "apply_and_undo",
            EditPermission::ApplyUndoAndRecover => "apply_undo_and_recover",
        });
        if self.presentation {
            answer["presentation"] = json!(true);
        }
        if let Some(requests) = answer["requests"].as_array_mut() {
            requests.push(json!({"method":"preview","revision":"string"}));
            if self.permission != EditPermission::Preview {
                requests.push(json!({"method":"apply","revision":"string"}));
                requests.push(json!({"method":"undo","revision":"string"}));
            }
            if self.permission == EditPermission::ApplyUndoAndRecover {
                requests.push(json!({"method":"preview_recovery","revision":"string"}));
                requests.push(json!({"method":"recover","revision":"string"}));
            }
        }
    }

    fn perform(
        &mut self,
        ws: &mut Workspace,
        grant: CaptureGrant<'_>,
        saved: &ComponentCapture,
        op: &str,
        token: &str,
        replay: Replay,
    ) -> Result<Value, CaptureError> {
        if (op != "preview" && self.permission == EditPermission::Preview)
            || (matches!(op, "preview_recovery" | "recover")
                && self.permission != EditPermission::ApplyUndoAndRecover)
        {
            return Err(CaptureError::Denied);
        }
        match (op, &mut self.stage) {
            ("preview", Stage::Approved { before, after }) if token == saved.revision() => {
                let result = match replay {
                    Replay::Prepare(worker) => match saved.prepare_edit_replay(ws, grant) {
                        Ok(job) => {
                            worker.try_send(job).map_err(|_| CaptureError::Replay)?;
                            return Ok(Value::Null);
                        },
                        Err(error) => Err(error),
                    },
                    Replay::Finish(result) => (*result).and_then(|baseline| {
                        if self.presentation {
                            baseline.preview_presentation(saved, ws, grant, before, after)
                        } else {
                            baseline.preview_edit(saved, ws, grant, before, after)
                        }
                    }),
                    Replay::Inline if self.presentation => {
                        saved.preview_presentation(ws, grant, before, after)
                    },
                    Replay::Inline => saved.preview_edit(ws, grant, before, after),
                };
                // A rejected candidate cannot repeatedly run on the UI thread.
                self.stage = Stage::Finished;
                let (pending, reply) = Pending::issue(result?, token, self.presentation);
                self.stage = Stage::Previewed(pending);
                Ok(reply)
            },
            ("apply", Stage::Previewed(pending)) if token == pending.token => {
                let undo = pending.preview.apply(ws, grant)?;
                let answer = json!({"applied":true,"revision":undo.revision()});
                self.stage = Stage::Applied {
                    undo: Box::new(undo),
                    recovery: None,
                };
                Ok(answer)
            },
            ("preview_recovery", Stage::Applied { undo, recovery })
                if token == undo.revision() && recovery.is_none() =>
            {
                let preview = undo.preview_recovery(ws, grant)?;
                let (pending, reply) = Pending::issue(preview, token, self.presentation);
                *recovery = Some(pending);
                Ok(reply)
            },
            ("recover", Stage::Applied { recovery, .. }) => {
                if recovery
                    .as_ref()
                    .is_none_or(|pending| token != pending.token)
                {
                    return Err(CaptureError::Stale);
                }
                // Consume the ticket even on conflict. Another interaction
                // requires a fresh preview with the original apply token.
                let mut pending = recovery.take().ok_or(CaptureError::Stale)?;
                let restored = pending.preview.apply(ws, grant)?;
                self.stage = Stage::Finished;
                Ok(json!({"recovered":true,"revision":restored.revision()}))
            },
            ("undo", Stage::Applied { undo, .. }) if token == undo.revision() => {
                let revision = undo.undo(ws, grant)?;
                self.stage = Stage::Finished;
                Ok(json!({"undone":true,"revision":revision}))
            },
            _ => Err(CaptureError::Stale),
        }
    }

    fn finish(&mut self, ws: &mut Workspace, grant: CaptureGrant<'_>) -> Option<bool> {
        match std::mem::replace(&mut self.stage, Stage::Finished) {
            Stage::Applied { mut undo, .. } => Some(undo.undo(ws, grant).is_ok()),
            _ => None,
        }
    }
}
