//! RFC 5322 / RFC 8601 / RFC 8617 message authentication, routing gate, and
//! sender-identity analysis. Operates strictly on the immutable root header
//! block without decoding message bodies or making network/DNS requests.

// keep-sorted start
#[path = "safety_checks.rs"]
mod checks;
#[path = "safety_headers.rs"]
mod headers;
#[path = "safety_route.rs"]
mod route;
// keep-sorted end
use {
    crate::AttachmentError,
    checks::*,
    headers::*,
    mailparse::{MailAddr, MailHeader},
    moonmail_core::{
        HopChip, HopTransport, MailboxAddress, MessageSafety, RawSafetyHeader, RouteHop,
        SafetyCheck, SafetyGroup, SafetyPill, SafetyVerdict,
    },
    route::*,
};

const MAX_RAW_HEADERS: usize = 24;
const MAX_HOPS: usize = 32;

/// Multi-tenant hosting and private public-suffix domains where separate
/// subdomains are independently controlled by unrelated parties.
const PRIVATE_MULTI_TENANT_SUFFIXES: &[&str] = &[
    "github.io",
    "gitlab.io",
    "pages.dev",
    "workers.dev",
    "r2.dev",
    "vercel.app",
    "netlify.app",
    "web.app",
    "firebaseapp.com",
    "appspot.com",
    "herokuapp.com",
    "fly.dev",
    "onrender.com",
    "railway.app",
    "azurewebsites.net",
    "cloudapp.net",
    "cloudfront.net",
    "amazonaws.com",
    "googleapis.com",
    "blogspot.com",
    "wordpress.com",
    "substack.com",
    "notion.site",
    "myshopify.com",
    "squarespace.com",
    "wixsite.com",
    "webflow.io",
    "surge.sh",
    "ngrok.io",
    "ngrok-free.app",
    "trycloudflare.com",
    "deno.dev",
    "glitch.me",
    "replit.dev",
    "repl.co",
    "pythonanywhere.com",
    "fastly.net",
    "akamaized.net",
    "edgekey.net",
    "eu.org",
    "uk.com",
    "us.com",
    "de.com",
    "co.com",
    "ru.com",
    "za.com",
    "ddns.net",
    "duckdns.org",
    "hopto.org",
    "zapto.org",
    "no-ip.org",
    "sytes.net",
    "b-cdn.net",
    "zendesk.com",
    "force.com",
    "mailgun.org",
    "sendgrid.net",
    "amazonses.com",
    "postmarkapp.com",
    "sparkpostmail.com",
    "mandrillapp.com",
];

const THREE_LABEL_SUFFIXES: &[&str] = &["s3.amazonaws.com", "storage.googleapis.com"];

/// Inspect a message's root headers with no trusted receiving server domains.
/// Any `Authentication-Results` header is treated as unverified so sender-
/// supplied headers on imported mail never appear verified.
pub fn inspect_safety(raw: &[u8]) -> Result<MessageSafety, AttachmentError> {
    inspect_safety_with_trust(raw, &[])
}

/// Inspect a message's root headers for DMARC, DKIM, SPF, ARC, BIMI,
/// hop-by-hop routing & TLS encryption, receiving gate boundary, and header
/// identity consistency.
///
/// Only `Authentication-Results` (and `Received-SPF`) headers placed above the
/// first untrusted external `Received` hop by a server matching
/// `trusted_auth_domains` are treated as authoritative.
pub fn inspect_safety_with_trust(
    raw: &[u8],
    trusted_auth_domains: &[String],
) -> Result<MessageSafety, AttachmentError> {
    let (headers, _) = mailparse::parse_headers(raw)?;

    let from_addrs = last_addresses(&headers, "From");
    let reply_to_addrs = last_addresses(&headers, "Reply-To");
    let return_path =
        first_header_value(&headers, "Return-Path").and_then(|v| extract_bracket_or_email(&v));
    let list_id = first_header_value(&headers, "List-Id");
    let sender_header = last_addresses(&headers, "Sender");

    let primary_from = from_addrs.first();
    let from_domain = primary_from
        .and_then(|addr| email_domain(&addr.address))
        .map(str::to_ascii_lowercase);

    // 1. Walk headers top-to-bottom to separate trusted receiving-boundary
    //    auth headers from anything added below an untrusted hop or by a server
    //    not in `trusted_auth_domains`.
    let mut trusted_auth: Option<(usize, AuthResultsHeader)> = None;
    let mut untrusted_auth_indices = Vec::new();
    let mut untrusted_auth_claim: Option<String> = None;
    let mut trusted_received_spf: Option<SpfFallback> = None;
    let mut seen_untrusted_hop = false;
    let mut auth_idx = 0usize;

    for header in &headers {
        let key = header.get_key_ref();
        if key.eq_ignore_ascii_case("Received") {
            let val = header.get_value();
            let parsed_hop = parse_single_received(&val);
            let by_trusted = parsed_hop
                .by_host
                .as_deref()
                .is_some_and(|by| host_matches_trusted(by, trusted_auth_domains));
            if !by_trusted && !parsed_hop.is_local {
                seen_untrusted_hop = true;
            }
        } else if key.eq_ignore_ascii_case("Authentication-Results") {
            let idx = auth_idx;
            auth_idx += 1;
            let val = header.get_value();
            let parsed = parse_auth_results(&val);
            let is_trusted_server = !seen_untrusted_hop
                && parsed
                    .authserv_id
                    .as_deref()
                    .is_some_and(|aid| host_matches_trusted(aid, trusted_auth_domains));
            if is_trusted_server && trusted_auth.is_none() {
                trusted_auth = Some((idx, parsed));
            } else {
                if untrusted_auth_claim.is_none() {
                    untrusted_auth_claim = parsed.authserv_id.clone();
                }
                untrusted_auth_indices.push(idx);
            }
        } else if key.eq_ignore_ascii_case("Received-SPF")
            && !seen_untrusted_hop
            && !trusted_auth_domains.is_empty()
            && trusted_received_spf.is_none()
        {
            let val = header.get_value();
            let verifier_matches = first_paren_content(&val)
                .and_then(|c| c.split(':').next())
                .map(str::trim)
                .filter(|v| !v.is_empty() && v.contains('.'))
                .is_none_or(|v| host_matches_trusted(v, trusted_auth_domains));
            if verifier_matches {
                trusted_received_spf = parse_received_spf(&val);
            }
        }
    }

    let primary_auth = trusted_auth.as_ref().map(|(_, auth)| auth);
    let authserv_id = primary_auth.and_then(|a| a.authserv_id.clone());

    // 2. Parse DKIM-Signature, ARC-Seal, BIMI headers.
    let dkim_sigs = collect_header_values(&headers, "DKIM-Signature");
    let arc_seals = collect_header_values(&headers, "ARC-Seal");
    let bimi_location = first_header_value(&headers, "BIMI-Location");

    // 3. Parse Received hop chain (bottom-to-top = delivery order).
    let received_headers = collect_header_values(&headers, "Received");
    let hops = parse_route_hops(
        &received_headers,
        authserv_id.as_deref(),
        trusted_auth_domains,
    );

    // 4. Determine DMARC / DKIM / SPF / ARC / BIMI checks strictly from the
    //    authoritative trusted Authentication-Results header.
    let mut checks = Vec::new();
    let dmarc_entry = primary_auth.and_then(|a| a.find_method("dmarc"));
    let dkim_entries: Vec<&AuthMethod> = primary_auth
        .map(|a| a.find_methods("dkim"))
        .unwrap_or_default();
    let spf_entry = primary_auth.and_then(|a| a.find_method("spf"));
    let arc_entry = primary_auth.and_then(|a| a.find_method("arc"));
    let bimi_entry = primary_auth.and_then(|a| a.find_method("bimi"));

    let arc_seal_top = arc_seals
        .iter()
        .filter_map(|v| parse_arc_seal(v))
        .max_by_key(|seal| seal.instance);

    // Only a trusted receiving server's `arc=pass` counts as a verified ARC pass.
    // Raw `ARC-Seal` headers from senders/relays are never trusted on their own.
    let arc_verified_pass = arc_entry.is_some_and(|e| e.result == "pass");

    let dkim_aligned_pass = dkim_entries.iter().any(|m| {
        m.result == "pass"
            && m.prop("header.d").is_some_and(|d| {
                from_domain
                    .as_deref()
                    .is_some_and(|f| domains_aligned(f, d))
            })
    });

    let spf_result = spf_entry
        .map(|e| e.result.as_str())
        .or_else(|| trusted_received_spf.as_ref().map(|f| f.result.as_str()));
    let spf_mailfrom = spf_entry
        .and_then(|e| e.prop("smtp.mailfrom"))
        .or_else(|| {
            trusted_received_spf
                .as_ref()
                .and_then(|f| f.mailfrom.as_deref())
        })
        .or(return_path.as_deref());
    let spf_aligned_pass = spf_result == Some("pass")
        && spf_mailfrom.and_then(email_domain).is_some_and(|m| {
            from_domain
                .as_deref()
                .is_some_and(|f| domains_aligned(f, m))
        });

    let dmarc_passed =
        dmarc_entry.is_some_and(|e| matches!(e.result.as_str(), "pass" | "bestguesspass"));
    let dmarc_failed = dmarc_entry.is_some_and(|e| e.result == "fail");

    // DMARC check
    checks.push(build_dmarc_check(
        dmarc_entry,
        from_domain.as_deref(),
        dkim_aligned_pass,
        spf_aligned_pass,
        untrusted_auth_claim.as_deref(),
        !received_headers.is_empty(),
    ));

    // DKIM check (evaluates all DKIM results, preferring aligned passing sigs)
    checks.push(build_dkim_check(
        &dkim_entries,
        &dkim_sigs,
        from_domain.as_deref(),
    ));

    // SPF check: only a trusted receiving-server ARC pass or aligned DMARC+DKIM
    // pass may downgrade a forwarding SPF failure; List-Id or raw ARC-Seal alone
    // never weakens a failed check.
    let trusted_forward_salvage = arc_verified_pass || (dmarc_passed && dkim_aligned_pass);
    checks.push(build_spf_check(
        spf_entry,
        trusted_received_spf.as_ref(),
        return_path.as_deref(),
        from_domain.as_deref(),
        trusted_forward_salvage,
    ));

    // ARC check
    if arc_entry.is_some() || arc_seal_top.is_some() || primary_auth.is_some() {
        checks.push(build_arc_check(arc_entry, arc_seal_top.as_ref()));
    }

    // BIMI check (only trusted receiving server result can pass)
    if bimi_entry.is_some() || bimi_location.is_some() {
        checks.push(build_bimi_check(bimi_entry, bimi_location.as_deref()));
    }

    // 5. Identity & spoofing checks.
    checks.push(build_identity_check(
        primary_from,
        &reply_to_addrs,
        return_path.as_deref(),
        list_id.as_deref(),
        sender_header.first(),
        dmarc_failed,
    ));

    if let Some(spoof_check) = build_lookalike_check(primary_from, &reply_to_addrs) {
        checks.push(spoof_check);
    }

    // 6. Build Raw Headers list highlighted by trust status.
    let raw_headers = build_raw_headers(&headers, &untrusted_auth_indices, &hops);

    // 7. Synthesize route summary, pills, and overall verdict.
    let (route_verdict, route_summary) =
        summarize_route(&hops, authserv_id.as_deref(), arc_verified_pass);
    let mut safety = MessageSafety {
        verdict: SafetyVerdict::Neutral,
        badge: String::new(),
        title: String::new(),
        summary: String::new(),
        route_verdict,
        route_summary,
        pills: Vec::new(),
        checks,
        hops,
        raw_headers,
    };
    recompute_summary(&mut safety, authserv_id.as_deref(), false);
    Ok(safety)
}

/// Recompute the top-level verdict, badge, title, summary, and pill strip
/// after optional app-level enrichments (S/MIME / OpenPGP, deceptive links,
/// blocked remote images) have been appended to `safety.checks`.
///
/// When `pending_crypto` is `true`, a completed `Pass` verdict is withheld
/// until end-to-end signature verification finishes.
pub fn recompute_summary(
    safety: &mut MessageSafety,
    receiving_gate: Option<&str>,
    pending_crypto: bool,
) {
    let mut pills = Vec::new();
    for id in ["dmarc", "dkim", "spf", "arc"] {
        if let Some(check) = safety.checks.iter().find(|c| c.id == id) {
            if id == "arc" && check.status == SafetyVerdict::Neutral {
                continue;
            }
            let short = match id {
                "dmarc" => format!("DMARC {}", short_status(check.status, &check.tag)),
                "dkim" => format!("DKIM {}", short_status(check.status, &check.tag)),
                "spf" => format!("SPF {}", short_status(check.status, &check.tag)),
                "arc" => format!("ARC {}", short_status(check.status, &check.tag)),
                _ => check.tag.clone(),
            };
            pills.push(SafetyPill {
                label: short,
                status: check.status,
            });
        }
    }

    if !safety.hops.is_empty() {
        let transport_pill = if safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::Plaintext)
        {
            SafetyPill {
                label: "Plaintext Hop".into(),
                status: SafetyVerdict::Fail,
            }
        } else if safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::TlsLegacy)
        {
            SafetyPill {
                label: "Legacy TLS".into(),
                status: SafetyVerdict::Fail,
            }
        } else if safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::Tls12)
        {
            SafetyPill {
                label: "TLS 1.2 Hop".into(),
                status: SafetyVerdict::Warn,
            }
        } else if safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::Tls13)
        {
            SafetyPill {
                label: "TLS 1.3".into(),
                status: SafetyVerdict::Pass,
            }
        } else if safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::EncryptedUnknown)
        {
            SafetyPill {
                label: "TLS Encrypted".into(),
                status: SafetyVerdict::Pass,
            }
        } else {
            SafetyPill {
                label: "Local Route".into(),
                status: SafetyVerdict::Neutral,
            }
        };
        pills.push(transport_pill);
    }

    if let Some(crypto) = safety.checks.iter().find(|c| c.id == "crypto")
        && (crypto.status != SafetyVerdict::Neutral || pending_crypto)
    {
        pills.push(SafetyPill {
            label: crypto.tag.clone(),
            status: crypto.status,
        });
    }

    if let Some(links) = safety.checks.iter().find(|c| c.id == "content")
        && links.status == SafetyVerdict::Fail
    {
        pills.push(SafetyPill {
            label: "Deceptive Link".into(),
            status: SafetyVerdict::Fail,
        });
    }

    safety.pills = pills;

    let any_fail = safety
        .checks
        .iter()
        .any(|c| c.status == SafetyVerdict::Fail)
        || safety.route_verdict == SafetyVerdict::Fail;
    let any_warn = safety
        .checks
        .iter()
        .any(|c| c.status == SafetyVerdict::Warn)
        || safety.route_verdict == SafetyVerdict::Warn;
    let dmarc_pass = safety
        .checks
        .iter()
        .any(|c| c.id == "dmarc" && c.status == SafetyVerdict::Pass);
    let any_auth_pass = safety.checks.iter().any(|c| {
        matches!(c.id.as_str(), "dmarc" | "dkim" | "spf" | "crypto")
            && c.status == SafetyVerdict::Pass
    });
    let arc_pass = safety
        .checks
        .iter()
        .any(|c| c.id == "arc" && c.status == SafetyVerdict::Pass);

    let gate = receiving_gate
        .or_else(|| {
            safety
                .hops
                .iter()
                .find(|h| h.boundary)
                .map(|h| h.host.as_str())
        })
        .unwrap_or("your receiving gate");

    if any_fail {
        safety.verdict = SafetyVerdict::Fail;
        let dmarc_failed = safety
            .checks
            .iter()
            .any(|c| c.id == "dmarc" && c.status == SafetyVerdict::Fail);
        let plaintext = safety
            .hops
            .iter()
            .any(|h| h.transport == HopTransport::Plaintext);
        let spoof_link = safety
            .checks
            .iter()
            .any(|c| c.id == "content" && c.status == SafetyVerdict::Fail);
        let crypto_fail = safety
            .checks
            .iter()
            .any(|c| c.id == "crypto" && c.status == SafetyVerdict::Fail);

        safety.badge = if dmarc_failed {
            "Unsafe · DMARC Failed".into()
        } else if crypto_fail {
            "Unsafe · Invalid Signature".into()
        } else if spoof_link {
            "Unsafe · Deceptive Link".into()
        } else if plaintext {
            "Unsafe · Plaintext Hop".into()
        } else {
            "Unsafe · Checks Failed".into()
        };
        safety.title = "Do Not Trust — Security Checks Failed".into();
        let mut reasons = Vec::new();
        if dmarc_failed {
            reasons.push("DMARC failed");
        }
        if plaintext {
            reasons.push("message crossed an unencrypted SMTP hop");
        }
        if spoof_link {
            reasons.push("deceptive mismatched links were found");
        }
        if crypto_fail {
            reasons.push("end-to-end signature failed verification");
        }
        if reasons.is_empty() {
            reasons.push("one or more authentication or identity checks failed");
        }
        safety.summary = format!(
            "High risk: {}. Inspect checks and routing gates before trusting or replying.",
            reasons.join(", ")
        );
    } else if pending_crypto {
        safety.verdict = SafetyVerdict::Neutral;
        safety.badge = "Checking signature…".into();
        safety.title = "Verifying Message Safety…".into();
        safety.summary = "Waiting for end-to-end S/MIME or OpenPGP signature verification to complete before finalizing the verdict.".into();
    } else if any_warn {
        safety.verdict = SafetyVerdict::Warn;
        if arc_pass && dmarc_pass {
            safety.badge = "Caution · Forwarded".into();
            safety.title = "Delivered via Relay with Caution".into();
            safety.summary = format!(
                "DMARC passed at {gate} via DKIM/ARC alignment, though forwarding or transport checks raised minor cautions."
            );
        } else if dmarc_pass {
            safety.badge = "Caution · Review Checks".into();
            safety.title = "Authenticated with Cautions".into();
            safety.summary = format!(
                "DMARC passed at {gate}, but one or more identity, relay, scan, or transport checks need review."
            );
        } else {
            safety.badge = "Caution · Partial Auth".into();
            safety.title = "Partially Verified Delivery".into();
            safety.summary = "Some authentication or routing signals are incomplete or softfailed. Review the checks and route below.".into();
        }
    } else if dmarc_pass || any_auth_pass {
        safety.verdict = SafetyVerdict::Pass;
        safety.badge = if dmarc_pass {
            "Verified · DMARC".into()
        } else {
            "Verified".into()
        };
        safety.title = if safety.route_verdict == SafetyVerdict::Pass {
            "Authenticated & Encrypted".into()
        } else {
            "Authenticated Sender".into()
        };
        safety.summary = format!(
            "Verified by {gate}. Sender authentication aligned cleanly with no spoofing or transport risks detected."
        );
    } else {
        safety.verdict = SafetyVerdict::Neutral;
        safety.badge = "Unverified".into();
        safety.title = "No Verified Authentication Headers".into();
        safety.summary = "No trusted receiving server verified DMARC, DKIM, or SPF for this message (typical for local copies, drafts, or imported mail).".into();
    }
}

fn short_status(status: SafetyVerdict, tag: &str) -> &'static str {
    let lower = tag.to_ascii_lowercase();
    if lower.contains("softfail") {
        return "Softfail";
    }
    if lower.contains("unverified") {
        return "Unverified";
    }
    match status {
        SafetyVerdict::Pass => "Pass",
        SafetyVerdict::Warn => "Caution",
        SafetyVerdict::Fail => "Fail",
        SafetyVerdict::Neutral => "None",
    }
}

// ---------------------------------------------------------------------------
// Authentication-Results (RFC 8601) parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct AuthMethod {
    method: String,
    result: String,
    comment: Option<String>,
    props: Vec<(String, String)>,
    raw: String,
}

impl AuthMethod {
    fn prop(&self, key: &str) -> Option<&str> {
        self.props
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    fn policy(&self, key: &str) -> Option<String> {
        let comment = self.comment.as_deref()?;
        for token in comment.split(|c: char| c.is_whitespace() || c == ';') {
            if let Some((k, v)) = token.split_once('=')
                && k.eq_ignore_ascii_case(key)
            {
                return Some(v.trim_matches(|c: char| c == ')' || c == '(').to_string());
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
struct AuthResultsHeader {
    authserv_id: Option<String>,
    methods: Vec<AuthMethod>,
}

impl AuthResultsHeader {
    fn find_method(&self, name: &str) -> Option<&AuthMethod> {
        self.methods
            .iter()
            .find(|m| m.method.eq_ignore_ascii_case(name))
    }

    fn find_methods(&self, name: &str) -> Vec<&AuthMethod> {
        self.methods
            .iter()
            .filter(|m| m.method.eq_ignore_ascii_case(name))
            .collect()
    }
}

fn parse_auth_results(value: &str) -> AuthResultsHeader {
    let parts = split_outside_parens(value, ';');
    let mut authserv_id = None;
    let mut methods = Vec::new();

    for (index, raw_part) in parts.into_iter().enumerate() {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        if index == 0 && !part.contains('=') {
            let host = strip_parens(part)
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if !host.is_empty() {
                authserv_id = Some(host);
            }
            continue;
        }
        if let Some(method) = parse_auth_method(part) {
            methods.push(method);
        }
    }

    AuthResultsHeader {
        authserv_id,
        methods,
    }
}

fn parse_auth_method(clause: &str) -> Option<AuthMethod> {
    let comment = first_paren_content(clause).map(str::to_string);
    let cleaned = strip_parens(clause);
    let mut tokens = cleaned.split_whitespace();
    let first = tokens.next()?;
    let (method, result) = first.split_once('=')?;
    let method = method.trim().to_ascii_lowercase();
    let result = result.trim().trim_matches('"').to_ascii_lowercase();
    if method.is_empty() || result.is_empty() {
        return None;
    }

    let mut props = Vec::new();
    for token in tokens {
        if let Some((k, v)) = token.split_once('=') {
            let v = v.trim_matches(|c: char| c == '"' || c == '<' || c == '>');
            props.push((k.trim().to_ascii_lowercase(), v.to_string()));
        }
    }

    Some(AuthMethod {
        method,
        result,
        comment,
        props,
        raw: clause.trim().to_string(),
    })
}

struct SpfFallback {
    result: String,
    client_ip: Option<String>,
    mailfrom: Option<String>,
    raw: String,
}

fn parse_received_spf(value: &str) -> Option<SpfFallback> {
    let trimmed = value.trim();
    let result = trimmed
        .split(|c: char| c.is_whitespace() || c == '(')
        .next()?
        .to_ascii_lowercase();
    if !matches!(
        result.as_str(),
        "pass" | "fail" | "softfail" | "neutral" | "none" | "temperror" | "permerror"
    ) {
        return None;
    }
    let cleaned = strip_parens(trimmed);
    let mut client_ip = None;
    let mut mailfrom = None;
    for part in cleaned.split([';', ' ']) {
        if let Some((k, v)) = part.trim().split_once('=') {
            let v = v.trim_matches(|c: char| c == '"' || c == '<' || c == '>');
            if k.eq_ignore_ascii_case("client-ip") {
                client_ip = Some(v.to_string());
            } else if k.eq_ignore_ascii_case("envelope-from")
                || k.eq_ignore_ascii_case("smtp.mailfrom")
            {
                mailfrom = Some(v.to_string());
            }
        }
    }
    Some(SpfFallback {
        result,
        client_ip,
        mailfrom,
        raw: trimmed.to_string(),
    })
}

struct ArcSealInfo {
    instance: u32,
    cv: String,
    domain: Option<String>,
    raw: String,
}

fn parse_arc_seal(value: &str) -> Option<ArcSealInfo> {
    let mut instance = None;
    let mut cv = None;
    let mut domain = None;
    for part in value.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if k.eq_ignore_ascii_case("i") {
                instance = v.parse::<u32>().ok();
            } else if k.eq_ignore_ascii_case("cv") {
                cv = Some(v.to_ascii_lowercase());
            } else if k.eq_ignore_ascii_case("d") {
                domain = Some(v.to_string());
            }
        }
    }
    Some(ArcSealInfo {
        instance: instance?,
        cv: cv.unwrap_or_else(|| "none".into()),
        domain,
        raw: value.trim().to_string(),
    })
}

fn parse_dkim_tag(sig: &str, key: &str) -> Option<String> {
    for part in sig.split(';') {
        if let Some((k, v)) = part.trim().split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

pub use headers::registrable_domain;
#[cfg(test)]
#[path = "safety_tests.rs"]
mod tests;
