use crate::safety::*;

pub(super) fn build_raw_headers(
    headers: &[MailHeader<'_>],
    untrusted_auth_indices: &[usize],
    hops: &[RouteHop],
) -> Vec<RawSafetyHeader> {
    let interesting = [
        "authentication-results",
        "arc-authentication-results",
        "arc-seal",
        "received-spf",
        "dkim-signature",
        "bimi-location",
        "received",
        "return-path",
        "reply-to",
        "list-id",
    ];
    let mut auth_idx = 0usize;
    let mut recv_idx = 0usize;
    let mut out = Vec::new();

    for header in headers {
        if out.len() >= MAX_RAW_HEADERS {
            break;
        }
        let key = header.get_key_ref();
        let lower = key.to_ascii_lowercase();
        if !interesting.contains(&lower.as_str()) {
            continue;
        }
        let val = header.get_value();
        let (status, untrusted) = if lower == "authentication-results" {
            let idx = auth_idx;
            auth_idx += 1;
            if untrusted_auth_indices.contains(&idx) {
                (SafetyVerdict::Neutral, true)
            } else if val.to_ascii_lowercase().contains("dmarc=fail")
                || val.to_ascii_lowercase().contains("dkim=fail")
                || val.to_ascii_lowercase().contains("spf=fail")
            {
                (SafetyVerdict::Fail, false)
            } else if val.to_ascii_lowercase().contains("softfail") {
                (SafetyVerdict::Warn, false)
            } else if val.to_ascii_lowercase().contains("dmarc=pass") {
                (SafetyVerdict::Pass, false)
            } else {
                (SafetyVerdict::Neutral, false)
            }
        } else if lower == "received" {
            let status = hops
                .len()
                .checked_sub(recv_idx + 1)
                .and_then(|i| hops.get(i))
                .map_or(SafetyVerdict::Neutral, |h| h.status);
            recv_idx += 1;
            (status, false)
        } else {
            (SafetyVerdict::Neutral, false)
        };

        out.push(RawSafetyHeader {
            name: key.to_string(),
            value: truncate(&val, 600),
            status,
            untrusted,
        });
    }

    out
}

// ---------------------------------------------------------------------------
// Low-level string, host-trust, and public-suffix helpers
// ---------------------------------------------------------------------------

pub(super) fn host_matches_trusted(host: &str, trusted_domains: &[String]) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    trusted_domains.iter().any(|trusted| {
        let trusted = trusted.trim().trim_end_matches('.').to_ascii_lowercase();
        if trusted.is_empty() {
            return false;
        }
        host == trusted
            || host
                .strip_suffix(&trusted)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

pub(super) fn first_header_value(headers: &[MailHeader<'_>], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|h| h.get_key_ref().eq_ignore_ascii_case(name))
        .map(MailHeader::get_value)
}

pub(super) fn collect_header_values(headers: &[MailHeader<'_>], name: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|h| h.get_key_ref().eq_ignore_ascii_case(name))
        .map(MailHeader::get_value)
        .collect()
}

pub(super) fn last_addresses(headers: &[MailHeader<'_>], name: &str) -> Vec<MailboxAddress> {
    let Some(header) = headers
        .iter()
        .rev()
        .find(|h| h.get_key_ref().eq_ignore_ascii_case(name))
    else {
        return Vec::new();
    };
    let Ok(parsed) = mailparse::addrparse_header(header) else {
        return Vec::new();
    };
    parsed
        .iter()
        .flat_map(|addr| match addr {
            MailAddr::Single(single) => vec![single.clone()],
            MailAddr::Group(group) => group.addrs.clone(),
        })
        .map(|single| MailboxAddress {
            name: single.display_name,
            address: single.addr,
        })
        .collect()
}

pub(super) fn email_domain(addr: &str) -> Option<&str> {
    let (_, domain) = addr.trim().rsplit_once('@')?;
    let domain = domain.trim().trim_matches(|c: char| c == '>' || c == '<');
    if domain.is_empty() {
        None
    } else {
        Some(domain)
    }
}

pub(super) fn extract_bracket_or_email(value: &str) -> Option<String> {
    if let Some(start) = value.find('<')
        && let Some(end) = value[start + 1..].find('>')
    {
        let inner = value[start + 1..start + 1 + end].trim();
        if !inner.is_empty() {
            return Some(inner.to_string());
        }
    }
    let trimmed = value.trim();
    if trimmed.contains('@') {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub(super) fn find_embedded_email(text: &str) -> Option<&str> {
    for token in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | ',' | ';')
    }) {
        if let Some((local, dom)) = token.split_once('@')
            && !local.is_empty()
            && dom.contains('.')
            && !dom.starts_with('.')
            && !dom.ends_with('.')
        {
            return Some(token);
        }
    }
    None
}

/// Public-suffix-aware registrable domain helper. Preserves tenant labels under
/// multi-tenant hosting suffixes (such as `github.io`, `pages.dev`,
/// `vercel.app`, `s3.amazonaws.com`) and common multi-label ccTLD suffixes so
/// independently controlled subdomains are never collapsed into one owner.
pub fn registrable_domain(host: &str) -> String {
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = lower.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }

    // 3-label private suffixes (e.g. `s3.amazonaws.com`, `storage.googleapis.com`).
    if labels.len() >= 4 {
        let last_three = labels[labels.len() - 3..].join(".");
        if THREE_LABEL_SUFFIXES.contains(&last_three.as_str()) {
            return labels[labels.len() - 4..].join(".");
        }
        // Regional S3 endpoints like `<bucket>.s3.us-east-1.amazonaws.com`.
        if labels[labels.len() - 2] == "amazonaws"
            && labels[labels.len() - 1] == "com"
            && labels.len() >= 5
            && labels[labels.len() - 4] == "s3"
        {
            return labels[labels.len() - 5..].join(".");
        }
    }

    // 2-label private / multi-tenant hosting suffixes (e.g. `github.io`).
    let last_two = labels[labels.len() - 2..].join(".");
    if PRIVATE_MULTI_TENANT_SUFFIXES.contains(&last_two.as_str()) {
        return labels[labels.len() - 3..].join(".");
    }

    // Standard 2-label ccTLD public suffixes (e.g. `co.uk`, `com.au`, `co.jp`).
    let second_last = labels[labels.len() - 2];
    let last = labels[labels.len() - 1];
    if last.len() == 2
        && matches!(
            second_last,
            "co" | "com"
                | "org"
                | "net"
                | "gov"
                | "govt"
                | "edu"
                | "ac"
                | "or"
                | "ne"
                | "go"
                | "me"
        )
    {
        return labels[labels.len() - 3..].join(".");
    }

    last_two
}

pub(super) fn domains_aligned(left: &str, right: &str) -> bool {
    let a = registrable_domain(left);
    let b = registrable_domain(right);
    !a.is_empty() && a == b
}

pub(super) fn split_outside_parens(input: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in input.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c == sep && depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + c.len_utf8();
            },
            _ => {},
        }
    }
    parts.push(&input[start..]);
    parts
}

pub(super) fn strip_parens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    for ch in input.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            },
            c if depth == 0 => out.push(c),
            _ => {},
        }
    }
    out
}

pub(super) fn first_paren_content(input: &str) -> Option<&str> {
    let start = input.find('(')?;
    let mut depth = 0usize;
    for (offset, ch) in input[start..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(input[start + 1..start + offset].trim());
                }
            },
            _ => {},
        }
    }
    None
}

pub(super) fn extract_bracket_ip(text: &str) -> Option<String> {
    let start = text.find('[')?;
    let end = text[start + 1..].find(']')?;
    let inner = text[start + 1..start + 1 + end].trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

pub(super) fn find_keyword(lower: &str, kw: &str) -> Option<usize> {
    let bytes = lower.as_bytes();
    let kw_len = kw.len();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find(kw) {
        let idx = pos + rel;
        let before_ok = idx == 0 || bytes[idx - 1].is_ascii_whitespace();
        let after_ok = idx + kw_len < bytes.len() && bytes[idx + kw_len].is_ascii_whitespace();
        if before_ok && after_ok {
            return Some(idx);
        }
        pos = idx + kw_len;
    }
    None
}

pub(super) fn format_delta(secs: i64) -> String {
    if secs < 0 {
        return format!("{secs}s skew");
    }
    if secs < 60 {
        return format!("+{secs}s");
    }
    let mins = secs / 60;
    let rem = secs % 60;
    if mins < 60 {
        return format!("+{mins}m {rem}s");
    }
    let hours = mins / 60;
    let rem_m = mins % 60;
    format!("+{hours}h {rem_m}m")
}

pub(super) fn truncate(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let end = s.floor_char_boundary(max_bytes);
    format!("{}…", &s[..end])
}
