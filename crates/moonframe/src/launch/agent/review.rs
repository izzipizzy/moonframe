//! Host-side proposal preparation, off-thread replay, `confirm.luau` shell
//! verification, and trusted review decisions (reject / conflict / stale / approve).

use {
    super::{
        discover::{
            ActiveLayoutReview, ActiveReview, ActiveThresholdReview, Discovery, HostState,
            discover, extract_width_constant, grant_for, layout_copy, layout_offer_for,
            mounted_owners, threshold_choices, threshold_copy,
        },
        session::{SharedBridge, error_json},
    },
    moonframe_core::{CaptureGrant, SemanticAction, Workspace},
    moonframe_providers::{
        to_json,
        window_agent::{
            proposal::{
                layout::{LayoutJob, LayoutPick, LayoutSession},
                threshold::{ThresholdGrant, ThresholdMode},
            },
            review::{
                LayoutReviewAdapter, ReviewController, ReviewError, ReviewSummary,
                ThresholdReviewAdapter, ThresholdReviewJob,
            },
        },
    },
    serde_json::{Value, json},
    std::{fs, path::Path, sync::Arc, time::Duration},
};

enum PreparedProposal {
    Reply(Value),
    Layout(LayoutJob, Value),
    Threshold(ThresholdReviewJob, Value),
}

impl SharedBridge {
    pub(super) fn handle_proposal(&self, input: &Value, is_undo: bool) -> Value {
        let req = input.clone();
        let Ok(prepared) =
            self.call_ws(move |ws, state| Ok(prepare_proposal(ws, state, &req, is_undo)))
        else {
            return error_json("unavailable");
        };
        match prepared {
            PreparedProposal::Reply(v) => v,
            PreparedProposal::Layout(job, ack) => {
                // Run inert replay strictly OFF the UI thread.
                let checked = job.run_inert(|_, _, _| Ok(()));
                self.call_ws(move |ws, state| {
                    let Some(ActiveReview::Layout(r)) = &mut state.active else {
                        return Ok(error_json("stale"));
                    };
                    let Ok(checked) = checked else {
                        state.archive_active("denied");
                        return Ok(error_json("unsupported"));
                    };
                    match r.controller.finish(ws, checked) {
                        Ok((summary, _)) => {
                            r.summary = Some(summary.clone());
                            state.proposal_count += 1;
                            Ok(ack)
                        },
                        Err(err) => {
                            state.archive_active("denied");
                            Ok(error_json(if err == ReviewError::Stale {
                                "stale"
                            } else {
                                "denied"
                            }))
                        },
                    }
                })
                .unwrap_or_else(|_| error_json("unavailable"))
            },
            PreparedProposal::Threshold(job, ack) => {
                let checked = job.run();
                self.call_ws(move |ws, state| {
                    let Some(ActiveReview::Threshold(r)) = &mut state.active else {
                        return Ok(error_json("stale"));
                    };
                    let Ok(checked) = checked else {
                        state.archive_active("denied");
                        return Ok(error_json("unsupported"));
                    };
                    match r.controller.finish(ws, checked) {
                        Ok((summary, _)) => {
                            r.summary = Some(summary.clone());
                            state.proposal_count += 1;
                            Ok(ack)
                        },
                        Err(err) => {
                            state.archive_active("denied");
                            Ok(error_json(if err == ReviewError::Stale {
                                "stale"
                            } else {
                                "denied"
                            }))
                        },
                    }
                })
                .unwrap_or_else(|_| error_json("unavailable"))
            },
        }
    }

    /// Trusted host-side review decision channel (NEVER exposed on `--agent` wire).
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn handle_review_command(&self, cmd: &Value) -> Value {
        match cmd["review"].as_str() {
            Some("summary") => self
                .call_ws(|_, state| {
                    let summary = match &state.active {
                        Some(ActiveReview::Layout(r)) => r.summary.as_ref(),
                        Some(ActiveReview::Threshold(r)) => r.summary.as_ref(),
                        None => None,
                    };
                    Ok(match summary {
                        Some(s) => {
                            json!({"ok": true, "pending": true, "summary": to_json(&s.to_data())})
                        },
                        None => json!({"ok": true, "pending": false}),
                    })
                })
                .unwrap_or_else(|e| json!({"ok": false, "error": e})),
            Some("reject") => self
                .call_ws(|_, state| match &mut state.active {
                    Some(ActiveReview::Layout(r)) => {
                        r.controller.reject();
                        Ok(json!({"ok": true, "state": "denied"}))
                    },
                    Some(ActiveReview::Threshold(r)) => {
                        r.controller.reject();
                        r.state = "denied";
                        Ok(json!({"ok": true, "state": "denied"}))
                    },
                    None => Ok(json!({"ok": false, "error": "no pending review"})),
                })
                .unwrap_or_else(|e| json!({"ok": false, "error": e})),
            Some("approve") => self.approve_pending(cmd["simulate_conflict"] == true),
            Some("check_confirm_shell") => self
                .call_ws(|ws, state| {
                    let summary = match &state.active {
                        Some(ActiveReview::Layout(r)) => r.summary.clone(),
                        Some(ActiveReview::Threshold(r)) => r.summary.clone(),
                        None => None,
                    };
                    Ok(match summary {
                        Some(s) => verify_confirm_shell(ws, &s),
                        None => json!({"ok": false, "error": "no pending review"}),
                    })
                })
                .unwrap_or_else(|e| json!({"ok": false, "error": e})),
            Some("check_state") => {
                let (Some(owner), Some(field)) = (
                    cmd["owner"].as_str().map(str::to_owned),
                    cmd["field"].as_str().map(str::to_owned),
                ) else {
                    return json!({"ok": false, "error": "missing owner or field"});
                };
                self.call_ws(move |ws, _| {
                    let value = ws
                        .slot(&owner)
                        .and_then(|s| s.state_field(&field))
                        .map(|d| to_json(&d));
                    Ok(json!({"ok": true, "value": value}))
                })
                .unwrap_or_else(|e| json!({"ok": false, "error": e}))
            },
            _ => json!({"ok": false, "error": "unknown review command"}),
        }
    }

    fn approve_pending(&self, simulate_conflict: bool) -> Value {
        let step = self.call_ws(move |ws, state| {
            let path = match &state.active {
                Some(ActiveReview::Layout(r)) => r.component_path.clone(),
                Some(ActiveReview::Threshold(r)) => r.module_path.clone(),
                None => return Ok(Err("no pending review".to_owned())),
            };
            let current = if simulate_conflict {
                "-- external edit\n".to_owned()
            } else {
                fs::read_to_string(&path).map_err(|_| "unreadable baseline".to_owned())?
            };
            match &mut state.active {
                Some(ActiveReview::Layout(r)) => match r.controller.approve(ws, &current) {
                    Ok(approved) => Ok(Ok((
                        approved,
                        path.parent().and_then(Path::parent).map(Path::to_path_buf),
                    ))),
                    Err(ReviewError::Conflict) => Ok(Err("conflict".to_owned())),
                    Err(ReviewError::Stale) => Ok(Err("stale".to_owned())),
                    Err(_) => Ok(Err("denied".to_owned())),
                },
                Some(ActiveReview::Threshold(r)) => match r.controller.approve(ws, &current) {
                    Ok(approved) => Ok(Ok((
                        approved,
                        path.parent()
                            .and_then(Path::parent)
                            .and_then(Path::parent)
                            .map(Path::to_path_buf),
                    ))),
                    Err(ReviewError::Conflict) => {
                        r.state = "conflict";
                        Ok(Err("conflict".to_owned()))
                    },
                    Err(ReviewError::Stale) => {
                        r.state = "denied";
                        Ok(Err("stale".to_owned()))
                    },
                    Err(_) => {
                        r.state = "denied";
                        Ok(Err("denied".to_owned()))
                    },
                },
                None => Ok(Err("no pending review".to_owned())),
            }
        });
        let (approved, root) = match step {
            Ok(Ok(pair)) => pair,
            Ok(Err(code)) => return json!({"ok": false, "error": code}),
            Err(e) => return json!({"ok": false, "error": e}),
        };
        let Some(root) = root.and_then(|p| p.canonicalize().ok()) else {
            return json!({"ok": false, "error": "denied"});
        };
        let Ok(rx) = approved.commit(root, || {}) else {
            return json!({"ok": false, "error": "commit_failed"});
        };
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => self
                .call_ws(|_, state| {
                    match &mut state.active {
                        Some(ActiveReview::Layout(r)) => {
                            let _ = r.controller.written();
                        },
                        Some(ActiveReview::Threshold(r)) => {
                            let _ = r.controller.written();
                            r.state = "written";
                            r.written = true;
                        },
                        None => {},
                    }
                    Ok(json!({"ok": true, "state": "written"}))
                })
                .unwrap_or_else(|e| json!({"ok": false, "error": e})),
            Ok(Err(err)) => json!({"ok": false, "error": format!("{err}")}),
            Err(_) => json!({"ok": false, "error": "commit_timeout"}),
        }
    }
}

fn prepare_proposal(
    ws: &Workspace,
    state: &mut HostState,
    input: &Value,
    is_undo: bool,
) -> PreparedProposal {
    let Some(fields) = input.as_object() else {
        return PreparedProposal::Reply(error_json("invalid_request"));
    };
    let Some(revision) = fields.get("revision").and_then(Value::as_str) else {
        return PreparedProposal::Reply(error_json("invalid_request"));
    };
    match discover(ws, state) {
        Discovery::Waiting => PreparedProposal::Reply(error_json("missing")),
        Discovery::PrivateLayout {
            owner,
            grant,
            revision: live_rev,
            rule,
            hit,
            ..
        } => {
            if fields.len() != 2 {
                return PreparedProposal::Reply(error_json("invalid_request"));
            }
            if live_rev != revision {
                return PreparedProposal::Reply(error_json("stale"));
            }
            let (layout_grant, component_path, component_name, intent) = if is_undo {
                let Some((inv, path, name)) = state.layout_inverse.take() else {
                    return PreparedProposal::Reply(error_json("denied"));
                };
                (inv, path, name, None)
            } else {
                if state.layout_inverse.is_some() {
                    return PreparedProposal::Reply(error_json("denied"));
                }
                let Some((g, path, name, _, intent)) = layout_offer_for(ws, &owner, &rule) else {
                    return PreparedProposal::Reply(error_json("denied"));
                };
                (g, path, name, Some(intent))
            };
            let Ok((resolved_rev, row)) = hit.resolve(ws, grant) else {
                return PreparedProposal::Reply(error_json("stale"));
            };
            if resolved_rev != revision {
                return PreparedProposal::Reply(error_json("stale"));
            }
            let mut grants: Vec<CaptureGrant<'static>> = mounted_owners(ws)
                .into_iter()
                .filter(|m| {
                    ws.slot(m)
                        .and_then(|s| s.loaded_components().ok())
                        .is_some_and(|list| list.iter().any(|c| c == &component_name))
                })
                .filter_map(|m| grant_for(ws, &m).ok())
                .collect();
            if !grants.iter().any(|g| g.owner == grant.owner) {
                grants.push(grant);
            }
            let Ok((mut session, client)) = LayoutSession::open(
                ws,
                LayoutPick {
                    owner: grant.owner,
                    revision,
                    row,
                },
                &grants,
                layout_grant,
                Arc::new(|| {}),
            ) else {
                return PreparedProposal::Reply(error_json("denied"));
            };
            let Ok(pending) = client.submit(input.clone()) else {
                return PreparedProposal::Reply(error_json("denied"));
            };
            session.drain(ws);
            let Ok(ack) = pending.try_recv() else {
                return PreparedProposal::Reply(error_json("unavailable"));
            };
            if ack.get("error").is_some() {
                return PreparedProposal::Reply(ack);
            }
            let Some(proposal_id) = ack["proposal"].as_str().map(str::to_owned) else {
                return PreparedProposal::Reply(error_json("unavailable"));
            };
            let mut controller = ReviewController::new(LayoutReviewAdapter::new(
                session,
                layout_copy(&rule.feature),
            ));
            let job = match controller.prepare(ws) {
                Ok(job) => job,
                Err(ReviewError::Stale) => return PreparedProposal::Reply(error_json("stale")),
                Err(_) => return PreparedProposal::Reply(error_json("denied")),
            };
            state.archive_active("superseded");
            let confirmation =
                intent.map(|i| json!({"site": rule.feature, "change": "threshold", "intent": i}));
            state.active = Some(ActiveReview::Layout(Box::new(ActiveLayoutReview {
                proposal_id,
                revision: revision.to_owned(),
                owner: grant.owner,
                grant,
                component_path,
                controller,
                client,
                summary: None,
                confirmation,
            })));
            PreparedProposal::Layout(job, ack)
        },
        Discovery::PublicAction {
            owner,
            grant,
            revision: live_rev,
            target,
            layout,
            ..
        } => {
            if fields.len()
                != if is_undo {
                    5
                } else {
                    6
                }
            {
                return PreparedProposal::Reply(error_json("invalid_request"));
            }
            if fields.get("owner").and_then(Value::as_str) != Some(owner.as_str()) {
                return PreparedProposal::Reply(error_json("unauthorized"));
            }
            let (Some(act), Some(id)) = (
                fields.get("action").and_then(Value::as_str),
                fields.get("id").and_then(Value::as_str),
            ) else {
                return PreparedProposal::Reply(error_json("invalid_request"));
            };
            if live_rev != revision {
                return PreparedProposal::Reply(error_json("stale"));
            }
            if (SemanticAction {
                action: act.into(),
                id: id.into(),
            }) != target
            {
                return PreparedProposal::Reply(error_json("denied"));
            }
            let Some(rule) = layout else {
                return PreparedProposal::Reply(error_json("denied"));
            };
            let (mode, choice_opt, module_path, feature_name, confirmation) = if is_undo {
                let Some((inv, path, feature)) = state.threshold_inverse.take() else {
                    return PreparedProposal::Reply(error_json("denied"));
                };
                (inv, None, path, feature, None)
            } else {
                if state.threshold_inverse.is_some() || rule.shown {
                    return PreparedProposal::Reply(error_json("denied"));
                }
                let (Some(width), Some(change)) =
                    (rule.width, fields.get("change").and_then(Value::as_str))
                else {
                    return PreparedProposal::Reply(error_json("invalid_request"));
                };
                let Some((key, next, intent)) = threshold_choices(&rule.feature, width)
                    .into_iter()
                    .find(|(k, ..)| k == change)
                else {
                    return PreparedProposal::Reply(error_json("unsupported"));
                };
                let Some(path) = ws
                    .slot(&owner)
                    .and_then(|s| s.source())
                    .map(Path::to_path_buf)
                else {
                    return PreparedProposal::Reply(error_json("missing"));
                };
                let Ok(source) = fs::read_to_string(&path) else {
                    return PreparedProposal::Reply(error_json("missing"));
                };
                let Some(constant) = extract_width_constant(&source, &rule.feature, rule.minimum)
                else {
                    return PreparedProposal::Reply(error_json("unsupported"));
                };
                let mod_name = owner.split('#').next().unwrap_or(&owner);
                let Ok(tgrant) = ThresholdGrant::new(
                    mod_name,
                    &source,
                    target,
                    &rule.feature,
                    &constant,
                    rule.minimum,
                    &[(key.as_str(), next, intent.as_str())],
                ) else {
                    return PreparedProposal::Reply(error_json("unsupported"));
                };
                let c = json!({"site": rule.feature, "change": key, "intent": intent});
                (
                    ThresholdMode::Apply(tgrant),
                    Some(key),
                    path,
                    rule.feature.clone(),
                    Some(c),
                )
            };
            let mut grants = vec![grant];
            let base = owner.split('#').next().unwrap_or(&owner);
            if base != owner
                && let Ok(bg) = grant_for(ws, base)
            {
                grants.push(bg);
            }
            let Ok(adapter) = ThresholdReviewAdapter::new(
                mode,
                grant.owner,
                revision,
                choice_opt,
                grants,
                threshold_copy(&feature_name),
            ) else {
                return PreparedProposal::Reply(error_json("unsupported"));
            };
            let mut controller = ReviewController::new(adapter);
            let job = match controller.prepare(ws) {
                Ok(job) => job,
                Err(ReviewError::Stale) => return PreparedProposal::Reply(error_json("stale")),
                Err(_) => return PreparedProposal::Reply(error_json("denied")),
            };
            state.archive_active("superseded");
            let proposal_id = format!("p{}", state.proposal_count + 1);
            let ack = json!({"proposed": true, "proposal": proposal_id, "revision": revision});
            state.active = Some(ActiveReview::Threshold(Box::new(ActiveThresholdReview {
                proposal_id,
                revision: revision.to_owned(),
                owner: grant.owner,
                grant,
                module_path,
                controller,
                summary: None,
                confirmation,
                state: "queued",
                written: false,
                loaded_revision: None,
            })));
            PreparedProposal::Threshold(job, ack)
        },
    }
}

fn verify_confirm_shell(ws: &Workspace, summary: &ReviewSummary) -> Value {
    let Ok(dir) = tempfile::tempdir() else {
        return json!({"ok": false, "error": "tempdir"});
    };
    let components = dir.path().join("components");
    if fs::create_dir(&components).is_err() {
        return json!({"ok": false, "error": "mkdir"});
    }
    for name in ["confirm", "dialog"] {
        let Some(comp) = ws.components().iter().find(|c| c.name == name) else {
            return json!({"ok": false, "error": format!("missing {name}")});
        };
        if fs::copy(&comp.path, components.join(format!("{name}.luau"))).is_err() {
            return json!({"ok": false, "error": format!("copy {name}")});
        }
    }
    if fs::write(
        dir.path().join("main.luau"),
        ReviewSummary::review_shell_luau(),
    )
    .is_err()
    {
        return json!({"ok": false, "error": "write shell"});
    }
    let mut review_ws = Workspace::open(dir.path(), false);
    review_ws.set_host("review", summary.to_data());
    if !review_ws.problems().is_empty() || review_ws.has_outgoing() {
        return json!({"ok": false, "error": "confirm shell problems"});
    }
    json!({
        "ok": true, "rendered": true, "title": summary.title,
        "message": summary.message, "items": summary.items.len(),
    })
}
