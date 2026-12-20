use crate::safety::*;

// ---------------------------------------------------------------------------
// Check builders
// ---------------------------------------------------------------------------

pub(super) fn build_dmarc_check(
    entry: Option<&AuthMethod>,
    from_domain: Option<&str>,
    dkim_aligned_pass: bool,
    spf_aligned_pass: bool,
    untrusted_authserv: Option<&str>,
    has_received: bool,
) -> SafetyCheck {
    let domain = from_domain.unwrap_or("sender domain");
    match entry {
        Some(m) => {
            let policy = m.policy("p");
            let tag = match &policy {
                Some(p) => format!("{} · p={p}", m.result),
                None => m.result.clone(),
            };
            let (status, detail) = match m.result.as_str() {
                "pass" | "bestguesspass" => {
                    let policy_note = match policy.as_deref() {
                        Some("reject") => "Domain enforces strict p=reject against spoofing.",
                        Some("quarantine") => "Domain enforces p=quarantine for unaligned mail.",
                        Some("none") => "Domain publishes a monitoring-only policy (p=none).",
                        _ => "Receiving gate recorded a passing DMARC result.",
                    };
                    let via = if dkim_aligned_pass && spf_aligned_pass {
                        "aligned with both SPF and DKIM"
                    } else if dkim_aligned_pass {
                        "aligned via DKIM"
                    } else if spf_aligned_pass {
                        "aligned via SPF"
                    } else {
                        "passed receiving-gate DMARC verification"
                    };
                    (
                        SafetyVerdict::Pass,
                        format!("Header From ({domain}) {via}. {policy_note}"),
                    )
                },
                "fail" => (
                    SafetyVerdict::Fail,
                    format!(
                        "Header From claims {domain}, but neither SPF nor DKIM passed with domain alignment. High spoofing likelihood."
                    ),
                ),
                "none" => (
                    SafetyVerdict::Warn,
                    format!(
                        "{domain} has no DMARC policy record; receiving gate could not enforce domain alignment."
                    ),
                ),
                other => (
                    SafetyVerdict::Warn,
                    format!("DMARC returned '{other}' for {domain}."),
                ),
            };
            SafetyCheck {
                id: "dmarc".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "DMARC Alignment & Policy".into(),
                status,
                tag,
                detail,
                evidence: m.raw.clone(),
            }
        },
        None => {
            if let Some(untrusted) = untrusted_authserv {
                return SafetyCheck {
                    id: "dmarc".into(),
                    group: SafetyGroup::AuthAndPolicy,
                    name: "DMARC Alignment & Policy".into(),
                    status: SafetyVerdict::Neutral,
                    tag: "unverified".into(),
                    detail: format!(
                        "Authentication-Results header came from an unverified server ({untrusted}) and was not trusted as your receiving gate."
                    ),
                    evidence: format!("Untrusted authserv-id: {untrusted}"),
                };
            }
            SafetyCheck {
                id: "dmarc".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "DMARC Alignment & Policy".into(),
                status: if has_received {
                    SafetyVerdict::Warn
                } else {
                    SafetyVerdict::Neutral
                },
                tag: "not recorded".into(),
                detail: if has_received {
                    "No Authentication-Results DMARC verdict was stamped by a trusted receiving mail server.".into()
                } else {
                    "No DMARC header present on this local message.".into()
                },
                evidence: "No trusted dmarc= clause in Authentication-Results".into(),
            }
        },
    }
}

pub(super) fn build_dkim_check(
    entries: &[&AuthMethod],
    sigs: &[String],
    from_domain: Option<&str>,
) -> SafetyCheck {
    let sig_d = sigs.first().and_then(|s| parse_dkim_tag(s, "d"));
    let sig_s = sigs.first().and_then(|s| parse_dkim_tag(s, "s"));

    if entries.is_empty() {
        return if let Some(first_sig) = sigs.first() {
            let d = sig_d.unwrap_or_else(|| "unknown".into());
            SafetyCheck {
                id: "dkim".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "DKIM Cryptographic Signature".into(),
                status: SafetyVerdict::Neutral,
                tag: format!("present · d={d}"),
                detail: format!(
                    "DKIM-Signature header present for {d}, but no trusted receiving server verified it."
                ),
                evidence: truncate(first_sig, 240),
            }
        } else {
            SafetyCheck {
                id: "dkim".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "DKIM Cryptographic Signature".into(),
                status: SafetyVerdict::Neutral,
                tag: "none".into(),
                detail: "No DKIM-Signature header found on this message.".into(),
                evidence: "No trusted dkim= result or DKIM-Signature present".into(),
            }
        };
    }

    let is_aligned = |m: &AuthMethod| -> bool {
        m.prop("header.d")
            .is_some_and(|d| from_domain.is_some_and(|f| domains_aligned(f, d)))
    };

    // Prefer an aligned passing DKIM signature, then any passing DKIM
    // signature, before falling back to a failed/other result.
    let chosen = entries
        .iter()
        .copied()
        .find(|m| m.result == "pass" && is_aligned(m))
        .or_else(|| entries.iter().copied().find(|m| m.result == "pass"))
        .unwrap_or(entries[0]);

    let other_failed_count = entries
        .iter()
        .copied()
        .filter(|m| m.result == "fail" && !std::ptr::eq(*m, chosen))
        .count();

    let signing_domain = chosen
        .prop("header.d")
        .map(str::to_string)
        .or(sig_d)
        .unwrap_or_default();
    let selector = chosen.prop("header.s").map(str::to_string).or(sig_s);
    let aligned = from_domain
        .is_some_and(|from| !signing_domain.is_empty() && domains_aligned(from, &signing_domain));
    let tag = if !signing_domain.is_empty() {
        format!("{} · d={signing_domain}", chosen.result)
    } else {
        chosen.result.clone()
    };

    let (status, detail) = match chosen.result.as_str() {
        "pass" => {
            let sel = selector
                .map(|s| format!(" (selector {s})"))
                .unwrap_or_default();
            let align_note = if aligned {
                "Aligned with header From."
            } else if !signing_domain.is_empty() {
                "Signed by a third-party domain (unaligned with header From)."
            } else {
                "Body and signed headers verified unchanged."
            };
            let extra_fail = if other_failed_count > 0 {
                format!(
                    " ({other_failed_count} additional DKIM {} failed.)",
                    if other_failed_count == 1 {
                        "signature"
                    } else {
                        "signatures"
                    }
                )
            } else {
                String::new()
            };
            (
                if aligned || signing_domain.is_empty() {
                    SafetyVerdict::Pass
                } else {
                    SafetyVerdict::Warn
                },
                format!(
                    "Valid DKIM signature by {}{sel}. {align_note}{extra_fail}",
                    if signing_domain.is_empty() {
                        "sender"
                    } else {
                        &signing_domain
                    }
                ),
            )
        },
        "fail" => (
            SafetyVerdict::Fail,
            format!(
                "DKIM signature failed verification{}. Message headers or body may have been altered in transit.",
                chosen
                    .comment
                    .as_deref()
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default()
            ),
        ),
        "none" => (
            SafetyVerdict::Warn,
            "Message was not DKIM-signed by the sending server.".into(),
        ),
        other => (
            SafetyVerdict::Warn,
            format!("DKIM verification returned '{other}'."),
        ),
    };

    let evidence = entries
        .iter()
        .map(|m| m.raw.as_str())
        .collect::<Vec<_>>()
        .join(" ; ");

    SafetyCheck {
        id: "dkim".into(),
        group: SafetyGroup::AuthAndPolicy,
        name: "DKIM Cryptographic Signature".into(),
        status,
        tag,
        detail,
        evidence,
    }
}

pub(super) fn build_spf_check(
    entry: Option<&AuthMethod>,
    fallback: Option<&SpfFallback>,
    return_path: Option<&str>,
    from_domain: Option<&str>,
    trusted_forward_salvage: bool,
) -> SafetyCheck {
    let result = entry
        .map(|m| m.result.as_str())
        .or_else(|| fallback.map(|f| f.result.as_str()));
    let mailfrom = entry
        .and_then(|m| m.prop("smtp.mailfrom"))
        .or_else(|| fallback.and_then(|f| f.mailfrom.as_deref()))
        .or(return_path);
    let client_ip = entry
        .and_then(|m| m.prop("client-ip"))
        .or_else(|| fallback.and_then(|f| f.client_ip.as_deref()));
    let evidence = entry
        .map(|m| m.raw.clone())
        .or_else(|| fallback.map(|f| f.raw.clone()))
        .unwrap_or_else(|| "No trusted spf= or Received-SPF header present".into());

    match result {
        Some(res) => {
            let tag = match client_ip {
                Some(ip) => format!("{res} · {ip}"),
                None => res.to_string(),
            };
            let (status, detail) = match res {
                "pass" => {
                    let ip_note = client_ip
                        .map(|ip| format!("Sending IP {ip}"))
                        .unwrap_or_else(|| "The sending server".into());
                    let mf_domain = mailfrom.and_then(email_domain);
                    let align_note = match (from_domain, mf_domain) {
                        (Some(f), Some(m)) if !domains_aligned(f, m) => {
                            format!(" Authorized for envelope domain {m} (differs from From: {f}).")
                        },
                        _ => " Authorized by sender domain's SPF policy.".into(),
                    };
                    (
                        SafetyVerdict::Pass,
                        format!("{ip_note} passed SPF.{align_note}"),
                    )
                },
                "softfail" => (
                    SafetyVerdict::Warn,
                    if trusted_forward_salvage {
                        "SPF softfailed because a forwarding relay sent the message, while trusted DKIM or ARC verification passed.".into()
                    } else {
                        "Sending host is not listed in the sender domain's SPF policy (~all softfail).".into()
                    },
                ),
                "fail" => {
                    if trusted_forward_salvage {
                        (
                            SafetyVerdict::Warn,
                            "SPF failed at the forwarding relay IP, but your receiving gate verified DKIM or ARC authenticity.".into(),
                        )
                    } else {
                        (
                            SafetyVerdict::Fail,
                            format!(
                                "Sending host{} is NOT authorized to send mail for this domain.",
                                client_ip.map(|ip| format!(" ({ip})")).unwrap_or_default()
                            ),
                        )
                    }
                },
                "neutral" | "none" => (
                    SafetyVerdict::Warn,
                    format!(
                        "SPF returned '{res}'; the sending domain does not restrict sending IPs."
                    ),
                ),
                other => (
                    SafetyVerdict::Warn,
                    format!("SPF check returned '{other}'."),
                ),
            };
            SafetyCheck {
                id: "spf".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "SPF Authorized Sending Host".into(),
                status,
                tag,
                detail,
                evidence,
            }
        },
        None => SafetyCheck {
            id: "spf".into(),
            group: SafetyGroup::AuthAndPolicy,
            name: "SPF Authorized Sending Host".into(),
            status: SafetyVerdict::Neutral,
            tag: "not recorded".into(),
            detail: "No trusted SPF verification result was recorded in the message headers."
                .into(),
            evidence,
        },
    }
}

pub(super) fn build_arc_check(
    entry: Option<&AuthMethod>,
    seal: Option<&ArcSealInfo>,
) -> SafetyCheck {
    let inst = seal.map(|s| s.instance);
    let domain = seal.and_then(|s| s.domain.as_deref());

    match entry {
        Some(m) => match m.result.as_str() {
            "pass" => {
                let tag = match inst {
                    Some(i) => format!("pass · i={i}"),
                    None => "pass".into(),
                };
                let relay = domain
                    .map(|d| format!("{d} "))
                    .unwrap_or_else(|| "An intermediate relay ".into());
                SafetyCheck {
                    id: "arc".into(),
                    group: SafetyGroup::AuthAndPolicy,
                    name: "ARC Forwarding Chain".into(),
                    status: SafetyVerdict::Pass,
                    tag,
                    detail: format!(
                        "{relay}sealed the pre-forward authentication chain and your receiving gate verified arc=pass."
                    ),
                    evidence: m.raw.clone(),
                }
            },
            "fail" => SafetyCheck {
                id: "arc".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "ARC Forwarding Chain".into(),
                status: SafetyVerdict::Fail,
                tag: "fail · broken chain".into(),
                detail: "ARC seal chain failed cryptographic validation at your receiving gate."
                    .into(),
                evidence: m.raw.clone(),
            },
            _ => SafetyCheck {
                id: "arc".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "ARC Forwarding Chain".into(),
                status: SafetyVerdict::Neutral,
                tag: "none · direct".into(),
                detail: "Delivered directly without intermediate ARC-sealing relays.".into(),
                evidence: m.raw.clone(),
            },
        },
        None => {
            if let Some(s) = seal {
                SafetyCheck {
                    id: "arc".into(),
                    group: SafetyGroup::AuthAndPolicy,
                    name: "ARC Forwarding Chain".into(),
                    status: SafetyVerdict::Neutral,
                    tag: format!("unverified · i={}", s.instance),
                    detail: format!(
                        "ARC-Seal header (cv={}) is present, but no trusted receiving server validated the chain.",
                        s.cv
                    ),
                    evidence: truncate(&s.raw, 240),
                }
            } else {
                SafetyCheck {
                    id: "arc".into(),
                    group: SafetyGroup::AuthAndPolicy,
                    name: "ARC Forwarding Chain".into(),
                    status: SafetyVerdict::Neutral,
                    tag: "none · direct".into(),
                    detail: "Delivered directly without intermediate ARC-sealing relays.".into(),
                    evidence: "No ARC-Seal headers present (direct delivery)".into(),
                }
            }
        },
    }
}

pub(super) fn build_bimi_check(entry: Option<&AuthMethod>, location: Option<&str>) -> SafetyCheck {
    match entry {
        Some(m) => {
            let status = match m.result.as_str() {
                "pass" => SafetyVerdict::Pass,
                "fail" => SafetyVerdict::Fail,
                _ => SafetyVerdict::Neutral,
            };
            let detail = match m.result.as_str() {
                "pass" => {
                    "Verified Brand Indicator / Mark Certificate (BIMI) passed at your receiving gate."
                        .into()
                },
                "fail" => "BIMI brand indicator verification failed.".into(),
                other => format!("BIMI check returned '{other}'."),
            };
            SafetyCheck {
                id: "bimi".into(),
                group: SafetyGroup::AuthAndPolicy,
                name: "BIMI Verified Brand Certificate".into(),
                status,
                tag: m.result.clone(),
                detail,
                evidence: m.raw.clone(),
            }
        },
        None => SafetyCheck {
            id: "bimi".into(),
            group: SafetyGroup::AuthAndPolicy,
            name: "BIMI Verified Brand Certificate".into(),
            status: SafetyVerdict::Neutral,
            tag: "unverified".into(),
            detail: "BIMI-Location header present, but not verified by a trusted receiving server."
                .into(),
            evidence: location
                .map(|l| format!("BIMI-Location: {l}"))
                .unwrap_or_default(),
        },
    }
}

pub(super) fn build_identity_check(
    from: Option<&MailboxAddress>,
    reply_to: &[MailboxAddress],
    return_path: Option<&str>,
    list_id: Option<&str>,
    sender: Option<&MailboxAddress>,
    dmarc_failed: bool,
) -> SafetyCheck {
    let from_addr = from.map(|a| a.address.as_str()).unwrap_or_default();
    let from_dom = email_domain(from_addr);
    let rp_dom = return_path.and_then(email_domain);
    let rt_addr = reply_to.first().map(|a| a.address.as_str());
    let rt_dom = rt_addr.and_then(email_domain);

    let rp_differs = matches!((from_dom, rp_dom), (Some(f), Some(r)) if !domains_aligned(f, r));
    let rt_differs = matches!((from_dom, rt_dom), (Some(f), Some(r)) if !domains_aligned(f, r));

    let mut ev_parts = Vec::new();
    if !from_addr.is_empty() {
        ev_parts.push(format!("From: {from_addr}"));
    }
    if let Some(rp) = return_path {
        ev_parts.push(format!("Return-Path: <{rp}>"));
    }
    if let Some(rt) = rt_addr {
        ev_parts.push(format!("Reply-To: {rt}"));
    }
    if let Some(lid) = list_id {
        ev_parts.push(format!("List-Id: {}", lid.trim()));
    }
    if let Some(s) = sender {
        ev_parts.push(format!("Sender: {}", s.address));
    }
    let evidence = if ev_parts.is_empty() {
        "No address headers found".into()
    } else {
        ev_parts.join(" | ")
    };

    if rt_differs && list_id.is_none() {
        let rt_display = rt_addr.unwrap_or("another address");
        let status = if dmarc_failed {
            SafetyVerdict::Fail
        } else {
            SafetyVerdict::Warn
        };
        return SafetyCheck {
            id: "identity".into(),
            group: SafetyGroup::IdentityAndContent,
            name: "Header Identity & Reply-To".into(),
            status,
            tag: "Reply-To mismatch".into(),
            detail: format!(
                "From is {from_addr}, but replies silently go to {rt_display} on a different domain."
            ),
            evidence,
        };
    }

    if rp_differs {
        let rp_display = return_path.unwrap_or("different domain");
        if list_id.is_some() || sender.is_some() {
            return SafetyCheck {
                id: "identity".into(),
                group: SafetyGroup::IdentityAndContent,
                name: "Header Identity Consistency".into(),
                status: SafetyVerdict::Warn,
                tag: "relay/list bounce".into(),
                detail: format!(
                    "Envelope Return-Path ({rp_display}) belongs to a mailing list or relay rather than {from_addr}."
                ),
                evidence,
            };
        }
        return SafetyCheck {
            id: "identity".into(),
            group: SafetyGroup::IdentityAndContent,
            name: "Header Identity Consistency".into(),
            status: if dmarc_failed {
                SafetyVerdict::Fail
            } else {
                SafetyVerdict::Warn
            },
            tag: "Return-Path differs".into(),
            detail: format!(
                "Envelope Return-Path ({rp_display}) is on a different domain than From ({from_addr})."
            ),
            evidence,
        };
    }

    SafetyCheck {
        id: "identity".into(),
        group: SafetyGroup::IdentityAndContent,
        name: "Header Identity Consistency".into(),
        status: if from_dom.is_some() {
            SafetyVerdict::Pass
        } else {
            SafetyVerdict::Neutral
        },
        tag: if from_dom.is_some() {
            "aligned".into()
        } else {
            "none".into()
        },
        detail: if from_dom.is_some() {
            "From, Return-Path, and Reply-To domains are consistent with no hidden redirect.".into()
        } else {
            "No sender address to compare.".into()
        },
        evidence,
    }
}

pub(super) fn build_lookalike_check(
    from: Option<&MailboxAddress>,
    reply_to: &[MailboxAddress],
) -> Option<SafetyCheck> {
    let from = from?;
    let from_dom = email_domain(&from.address).unwrap_or_default();

    let punycode = from_dom.to_ascii_lowercase().contains("xn--")
        || reply_to.iter().any(|a| {
            email_domain(&a.address).is_some_and(|d| d.to_ascii_lowercase().contains("xn--"))
        });
    if punycode {
        return Some(SafetyCheck {
            id: "lookalike".into(),
            group: SafetyGroup::IdentityAndContent,
            name: "Lookalike & Punycode Check".into(),
            status: SafetyVerdict::Fail,
            tag: "xn-- IDN domain".into(),
            detail: "Sender or Reply-To uses an encoded internationalized (punycode xn--) domain, a common lookalike spoofing technique.".into(),
            evidence: format!("From: {}", from.address),
        });
    }

    if let Some(display) = from.name.as_deref()
        && let Some(embedded) = find_embedded_email(display)
        && let Some(embedded_dom) = email_domain(embedded)
        && !from_dom.is_empty()
        && !domains_aligned(from_dom, embedded_dom)
    {
        return Some(SafetyCheck {
            id: "lookalike".into(),
            group: SafetyGroup::IdentityAndContent,
            name: "Display Name Spoofing Check".into(),
            status: SafetyVerdict::Fail,
            tag: "impersonated address".into(),
            detail: format!(
                "Display name pretends to be {embedded}, while the real sending address is {}.",
                from.address
            ),
            evidence: format!("Display name: \"{display}\" <{}>", from.address),
        });
    }

    None
}
