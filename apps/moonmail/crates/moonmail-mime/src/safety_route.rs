use crate::safety::*;

// ---------------------------------------------------------------------------
// Received hop chain parsing (delivery order: Origin -> Receiving Gate)
// ---------------------------------------------------------------------------

pub(super) struct RawHop {
    from_helo: Option<String>,
    from_rdns: Option<String>,
    from_ip: Option<String>,
    pub(super) by_host: Option<String>,
    protocol: Option<String>,
    transport: HopTransport,
    tls_label: Option<String>,
    timestamp_text: Option<String>,
    timestamp_unix: Option<i64>,
    pub(super) is_local: bool,
}

pub(super) fn parse_route_hops(
    received_top_down: &[String],
    authserv_id: Option<&str>,
    trusted_auth_domains: &[String],
) -> Vec<RouteHop> {
    let raw_hops: Vec<RawHop> = received_top_down
        .iter()
        .take(MAX_HOPS)
        .rev()
        .map(|raw| parse_single_received(raw))
        .collect();

    if raw_hops.is_empty() {
        return Vec::new();
    }

    let boundary_idx = authserv_id
        .and_then(|aid| {
            let aid_reg = registrable_domain(aid);
            raw_hops.iter().rposition(|h| {
                h.by_host.as_deref().is_some_and(|by| {
                    by.eq_ignore_ascii_case(aid)
                        || (!aid_reg.is_empty() && registrable_domain(by) == aid_reg)
                })
            })
        })
        .or_else(|| {
            if trusted_auth_domains.is_empty() {
                None
            } else {
                raw_hops.iter().rposition(|h| {
                    h.by_host
                        .as_deref()
                        .is_some_and(|by| host_matches_trusted(by, trusted_auth_domains))
                })
            }
        });

    let total = raw_hops.len();
    let mut hops = Vec::with_capacity(total);
    let mut prev_ts: Option<i64> = None;

    for (idx, hop) in raw_hops.into_iter().enumerate() {
        let step = idx + 1;
        let boundary = boundary_idx == Some(idx);

        let delta = match (prev_ts, hop.timestamp_unix) {
            (None, Some(_)) => Some("origin".into()),
            (Some(prev), Some(curr)) => Some(format_delta(curr - prev)),
            _ => None,
        };
        if hop.timestamp_unix.is_some() {
            prev_ts = hop.timestamp_unix;
        }

        let rdns_match = evaluate_rdns_match(
            hop.from_helo.as_deref(),
            hop.from_rdns.as_deref(),
            hop.is_local,
        );

        let mut chips = Vec::new();
        let mut status = SafetyVerdict::Pass;

        match hop.transport {
            HopTransport::Tls13 => chips.push(HopChip {
                label: hop
                    .tls_label
                    .clone()
                    .unwrap_or_else(|| "ESMTPS · TLSv1.3".into()),
                status: SafetyVerdict::Pass,
            }),
            HopTransport::Tls12 => {
                chips.push(HopChip {
                    label: hop
                        .tls_label
                        .clone()
                        .unwrap_or_else(|| "ESMTPS · TLSv1.2".into()),
                    status: SafetyVerdict::Warn,
                });
                if status < SafetyVerdict::Warn {
                    status = SafetyVerdict::Warn;
                }
            },
            HopTransport::TlsLegacy => {
                chips.push(HopChip {
                    label: hop
                        .tls_label
                        .clone()
                        .unwrap_or_else(|| "Legacy TLS (unsafe)".into()),
                    status: SafetyVerdict::Fail,
                });
                status = SafetyVerdict::Fail;
            },
            HopTransport::EncryptedUnknown => chips.push(HopChip {
                label: hop
                    .tls_label
                    .clone()
                    .unwrap_or_else(|| "ESMTPS · Encrypted".into()),
                status: SafetyVerdict::Pass,
            }),
            HopTransport::Plaintext => {
                chips.push(HopChip {
                    label: "Plain SMTP (NO TLS)".into(),
                    status: SafetyVerdict::Fail,
                });
                status = SafetyVerdict::Fail;
            },
            HopTransport::Local => chips.push(HopChip {
                label: hop
                    .protocol
                    .clone()
                    .unwrap_or_else(|| "Local / Internal".into()),
                status: SafetyVerdict::Neutral,
            }),
        }

        match rdns_match {
            Some(true) => chips.push(HopChip {
                label: "rDNS ✓ match".into(),
                status: SafetyVerdict::Pass,
            }),
            Some(false) => {
                let helo_chip = hop
                    .from_helo
                    .as_deref()
                    .map(|h| format!("HELO mismatch ({h})"))
                    .unwrap_or_else(|| "rDNS ✕ unverified".into());
                chips.push(HopChip {
                    label: helo_chip,
                    status: if hop.transport == HopTransport::Plaintext {
                        SafetyVerdict::Fail
                    } else {
                        SafetyVerdict::Warn
                    },
                });
                if hop.transport == HopTransport::Plaintext {
                    status = SafetyVerdict::Fail;
                } else if status < SafetyVerdict::Warn {
                    status = SafetyVerdict::Warn;
                }
            },
            None => {},
        }

        if boundary && authserv_id.is_some() {
            chips.push(HopChip {
                label: "Stamped Auth-Results".into(),
                status: SafetyVerdict::Pass,
            });
        }

        let role = if boundary {
            "Receiving Gate · Auth Boundary".into()
        } else if idx == 0 {
            "Origin Sender MTA".into()
        } else if hop.is_local && idx == total - 1 {
            "Internal Mailbox Delivery".into()
        } else {
            "Transit Relay".into()
        };

        // Keep receiver (`host`) and sender (`from_host` + `ip`) strictly
        // separate so a card never pairs one server's name with another's IP.
        let host = hop
            .by_host
            .clone()
            .unwrap_or_else(|| "Unknown receiving server".into());
        let from_host = hop.from_rdns.clone().or_else(|| hop.from_helo.clone());

        let from_desc = from_host.as_deref().unwrap_or("upstream host");

        let note = match hop.transport {
            HopTransport::Plaintext => format!(
                "Received from {from_desc} over unencrypted SMTP without TLS — traffic could be read or modified in transit."
            ),
            HopTransport::TlsLegacy => {
                format!("Received from {from_desc} using deprecated TLS/SSL protocol.")
            },
            HopTransport::Tls13 => {
                if boundary {
                    format!(
                        "Receiving MX accepted mail from {from_desc} over TLS 1.3 and stamped authentication results."
                    )
                } else {
                    format!("Encrypted handoff from {from_desc} over TLS 1.3.")
                }
            },
            HopTransport::Tls12 => {
                format!("Encrypted handoff from {from_desc} over older TLS 1.2.")
            },
            HopTransport::EncryptedUnknown => format!(
                "Encrypted handoff from {from_desc} ({}).",
                hop.protocol.as_deref().unwrap_or("ESMTPS")
            ),
            HopTransport::Local => format!("Internal provider handoff from {from_desc}."),
        };

        hops.push(RouteHop {
            step,
            role,
            boundary,
            status,
            host,
            from_host,
            ip: hop.from_ip,
            claimed_helo: hop.from_helo,
            rdns_match,
            transport: hop.transport,
            tls_detail: hop.tls_label,
            timestamp: hop.timestamp_text,
            delta,
            chips,
            note,
        });
    }

    hops
}

pub(super) fn parse_single_received(raw: &str) -> RawHop {
    let (body, ts_part) = match raw.rsplit_once(';') {
        Some((left, right)) => (left.trim(), Some(right.trim())),
        None => (raw.trim(), None),
    };

    let timestamp_text = ts_part.filter(|s| !s.is_empty()).map(str::to_string);
    let timestamp_unix = ts_part.and_then(|s| mailparse::dateparse(s).ok());

    let (from_helo, from_rdns, from_ip) = parse_received_from(body);
    let by_host = parse_received_by(body);
    let protocol = parse_received_with(body);
    let receiver_transport_section = extract_receiver_transport_section(body);

    let is_local = is_internal_hop(
        from_ip.as_deref(),
        from_helo.as_deref(),
        from_rdns.as_deref(),
        by_host.as_deref(),
        protocol.as_deref(),
    );

    let (transport, tls_label) =
        detect_hop_transport(&receiver_transport_section, protocol.as_deref(), is_local);

    RawHop {
        from_helo,
        from_rdns,
        from_ip,
        by_host,
        protocol,
        transport,
        tls_label,
        timestamp_text,
        timestamp_unix,
        is_local,
    }
}

/// Extract ONLY the receiver-generated transport metadata after `by <host>`
/// (narrowing to `with ...` when present after `by`), stopping before any
/// `for <...>` clause. Strictly excludes sender-controlled `from` HELO/rDNS
/// names so a sender cannot spoof TLS via its hostname.
fn extract_receiver_transport_section(body: &str) -> String {
    let lower = body.to_ascii_lowercase();
    let base = if let Some(by_pos) = find_keyword(&lower, "by") {
        let after_by = &body[by_pos + 2..].trim_start();
        // Skip the `by` hostname token itself so only receiver metadata remains.
        let host_end = after_by
            .find(|c: char| c.is_whitespace() || c == '(' || c == ';')
            .unwrap_or(after_by.len());
        let after_host = after_by[host_end..].trim_start();
        let after_host_lower = after_host.to_ascii_lowercase();
        if let Some(with_pos) = find_keyword(&after_host_lower, "with") {
            &after_host[with_pos..]
        } else {
            after_host
        }
    } else if let Some(with_pos) = find_keyword(&lower, "with") {
        &body[with_pos..]
    } else {
        return String::new();
    };
    let base_lower = base.to_ascii_lowercase();
    let end = find_keyword(&base_lower, "for").unwrap_or(base.len());
    base[..end].trim().to_string()
}

fn parse_received_from(body: &str) -> (Option<String>, Option<String>, Option<String>) {
    let lower = body.to_ascii_lowercase();
    let Some(start) = find_keyword(&lower, "from") else {
        return (None, None, None);
    };
    let rest = body[start + 4..].trim_start();
    let end = find_keyword(&rest.to_ascii_lowercase(), "by")
        .or_else(|| find_keyword(&rest.to_ascii_lowercase(), "with"))
        .unwrap_or(rest.len());
    let segment = rest[..end].trim();

    let helo = segment
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_matches(|c: char| c == '[' || c == ']').to_string());

    let paren = first_paren_content(segment);
    let ip = paren
        .and_then(extract_bracket_ip)
        .or_else(|| extract_bracket_ip(segment));

    let rdns = paren.and_then(|p| {
        let before_bracket = p.split('[').next().unwrap_or(p).trim();
        let tok = before_bracket
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_matches(|c: char| c == ',' || c == ';');
        if tok.is_empty() || tok.contains('=') {
            None
        } else {
            Some(tok.to_string())
        }
    });

    (helo, rdns, ip)
}

fn parse_received_by(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let start = find_keyword(&lower, "by")?;
    let rest = body[start + 2..].trim_start();
    let host = rest
        .split(|c: char| c.is_whitespace() || c == '(' || c == ';')
        .next()?
        .trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn parse_received_with(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let search_region = match find_keyword(&lower, "by") {
        Some(by_pos) => &body[by_pos..],
        None => body,
    };
    let region_lower = search_region.to_ascii_lowercase();
    let start = find_keyword(&region_lower, "with")?;
    let rest = search_region[start + 4..].trim_start();
    let proto = rest
        .split(|c: char| c.is_whitespace() || c == '(' || c == ';')
        .next()?
        .trim();
    if proto.is_empty() {
        None
    } else {
        Some(proto.to_string())
    }
}

fn format_tls_label(proto_upper: &str, tls_version: &str) -> String {
    let standard_proto = matches!(
        proto_upper,
        "ESMTPS"
            | "ESMTP"
            | "ESMTPSA"
            | "SMTPS"
            | "SMTP"
            | "UTF8SMTPS"
            | "UTF8SMTPSA"
            | "HTTPS"
            | "LMTPS"
            | "LMTP+TLS"
    );
    if standard_proto {
        format!("{proto_upper} · {tls_version}")
    } else {
        tls_version.to_string()
    }
}

fn detect_hop_transport(
    receiver_section: &str,
    protocol: Option<&str>,
    is_local: bool,
) -> (HopTransport, Option<String>) {
    let lower = receiver_section.to_ascii_lowercase();
    let proto_upper = protocol.unwrap_or_default().to_ascii_uppercase();

    // Read explicit TLS details from the receiver-only transport section first
    // so headers such as `with Microsoft SMTP Server (version=TLS1_2, ...)` or
    // `with ESMTP (version=TLS1_3, ...)` are recognized accurately while still
    // excluding sender-controlled hostnames.
    if lower.contains("tlsv1.3") || lower.contains("tls1_3") || lower.contains("tls 1.3") {
        return (
            HopTransport::Tls13,
            Some(format_tls_label(&proto_upper, "TLSv1.3")),
        );
    }
    if lower.contains("tlsv1.2") || lower.contains("tls1_2") || lower.contains("tls 1.2") {
        return (
            HopTransport::Tls12,
            Some(format_tls_label(&proto_upper, "TLSv1.2")),
        );
    }
    if lower.contains("tlsv1.1")
        || lower.contains("tlsv1.0")
        || lower.contains("tls1_0")
        || lower.contains("tls1_1")
        || lower.contains("sslv3")
        || lower.contains("sslv2")
    {
        return (HopTransport::TlsLegacy, Some("Legacy TLS/SSL".into()));
    }

    let encrypted_proto = matches!(
        proto_upper.as_str(),
        "ESMTPS"
            | "ESMTPSA"
            | "SMTPS"
            | "UTF8SMTPS"
            | "UTF8SMTPSA"
            | "HTTPS"
            | "LMTP+TLS"
            | "LMTPS"
    );
    if encrypted_proto || has_receiver_tls_marker(&lower) {
        return (
            HopTransport::EncryptedUnknown,
            Some(format_tls_label(&proto_upper, "TLS")),
        );
    }

    if is_local {
        return (
            HopTransport::Local,
            if proto_upper.is_empty() {
                Some("Local".into())
            } else {
                Some(proto_upper)
            },
        );
    }

    let explicit_plaintext = matches!(
        proto_upper.as_str(),
        "SMTP" | "ESMTP" | "ESMTPA" | "UTF8SMTP" | "UTF8SMTPA" | "HTTP"
    );
    if explicit_plaintext || lower.contains("no tls") {
        return (HopTransport::Plaintext, Some("Plain SMTP (NO TLS)".into()));
    }

    (HopTransport::Local, protocol.map(str::to_string))
}

fn has_receiver_tls_marker(lower_receiver_section: &str) -> bool {
    lower_receiver_section.contains("using tls")
        || lower_receiver_section.contains("version=tls")
        || lower_receiver_section.contains("cipher=")
}

fn is_internal_hop(
    ip: Option<&str>,
    helo: Option<&str>,
    rdns: Option<&str>,
    by: Option<&str>,
    protocol: Option<&str>,
) -> bool {
    if let Some(proto) = protocol {
        let up = proto.to_ascii_uppercase();
        if matches!(up.as_str(), "LMTP" | "LOCAL" | "IMAP" | "INTERNAL" | "MAPI") {
            return true;
        }
    }
    if let Some(ip) = ip
        && is_private_or_loopback_ip(ip)
    {
        return true;
    }
    if let (Some(from_host), Some(by_host)) = (rdns.or(helo), by)
        && from_host.contains('.')
        && by_host.contains('.')
    {
        let f = registrable_domain(from_host);
        let b = registrable_domain(by_host);
        if !f.is_empty() && f == b {
            return true;
        }
    }
    false
}

fn is_private_or_loopback_ip(ip: &str) -> bool {
    let clean = ip.strip_prefix("IPv6:").unwrap_or(ip);
    clean == "::1"
        || clean.starts_with("127.")
        || clean.starts_with("10.")
        || clean.starts_with("192.168.")
        || clean.starts_with("fe80:")
        || clean.starts_with("fc")
        || clean.starts_with("fd")
        || clean.strip_prefix("172.").is_some_and(|rest| {
            rest.split('.')
                .next()
                .and_then(|o| o.parse::<u8>().ok())
                .is_some_and(|o| (16..=31).contains(&o))
        })
}

fn evaluate_rdns_match(helo: Option<&str>, rdns: Option<&str>, is_local: bool) -> Option<bool> {
    if is_local {
        return None;
    }
    let helo = helo?;
    if !helo.contains('.')
        || helo
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ':')
    {
        return None;
    }
    let rdns = rdns?;
    if rdns.eq_ignore_ascii_case("unknown") {
        return Some(false);
    }
    if !rdns.contains('.') {
        return None;
    }
    Some(domains_aligned(helo, rdns))
}

pub(super) fn summarize_route(
    hops: &[RouteHop],
    authserv_id: Option<&str>,
    arc_passed: bool,
) -> (SafetyVerdict, String) {
    if hops.is_empty() {
        return (
            SafetyVerdict::Neutral,
            "No Received routing headers found on this message".into(),
        );
    }
    let count = hops.len();
    let hop_word = if count == 1 { "hop" } else { "hops" };

    let has_plain = hops.iter().any(|h| h.transport == HopTransport::Plaintext);
    let has_legacy = hops.iter().any(|h| h.transport == HopTransport::TlsLegacy);
    let has_tls12 = hops.iter().any(|h| h.transport == HopTransport::Tls12);
    let has_rdns_fail = hops.iter().any(|h| h.rdns_match == Some(false));
    let all_tls13_or_local = hops
        .iter()
        .all(|h| matches!(h.transport, HopTransport::Tls13 | HopTransport::Local))
        && hops.iter().any(|h| h.transport == HopTransport::Tls13);

    let verdict = if has_plain || has_legacy {
        SafetyVerdict::Fail
    } else if has_tls12 || has_rdns_fail {
        SafetyVerdict::Warn
    } else if hops.iter().any(|h| {
        matches!(
            h.transport,
            HopTransport::Tls13 | HopTransport::EncryptedUnknown
        )
    }) {
        SafetyVerdict::Pass
    } else {
        SafetyVerdict::Neutral
    };

    let mut notes = vec![format!("{count} {hop_word}")];
    if has_plain {
        notes.push("Plaintext SMTP detected".into());
    } else if has_legacy {
        notes.push("Deprecated TLS/SSL detected".into());
    } else if all_tls13_or_local {
        notes.push("End-to-end TLS 1.3".into());
    } else if has_tls12 {
        notes.push("Encrypted (includes TLS 1.2 hop)".into());
    } else if verdict == SafetyVerdict::Pass {
        notes.push("Encrypted transit".into());
    } else {
        notes.push("Internal / local delivery".into());
    }

    if has_rdns_fail {
        notes.push("rDNS/HELO mismatch".into());
    }
    if arc_passed {
        notes.push("ARC sealed".into());
    }
    if let Some(gate) = authserv_id {
        notes.push(format!("Gate: {gate}"));
    }

    (verdict, notes.join(" · "))
}
