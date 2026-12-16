//! Compatibility API for the original declared disabled reason policy.
use {
    crate::window_agent::proposal::site,
    moonframe_core::{CaptureError, ComponentCapture, Data, MAX_SOURCE, Workspace},
};

pub type PrefixEdit = site::SiteEdit;
pub type PrefixUndo = site::SiteUndo;
pub type PrefixCaptures<'a> = site::SiteCaptures<'a>;
pub type PrefixPreview<'a> = site::SitePreview<'a>;
pub type PendingPrefix<'a> = site::PendingSite<'a>;
pub type PrefixJob = site::SiteJob;
pub type CheckedPrefix = site::CheckedSite;
pub type WrittenPrefix = site::WrittenSite;

const MARKER: &str = r#"local DISABLED_REASON_PREFIX = """#;

pub fn valid_prefix(prefix: &str) -> bool {
    prefix.len() <= 48
        && prefix.bytes().any(|b| b.is_ascii_alphabetic())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b':' | b'-'))
}

// Accept only the first statement after blank lines and simple line comments.
// This excludes strings, block comments, local scopes and other initializers.
// The one other mention must be the display concatenation.
pub(super) fn rewrite(before: &str, prefix: &str) -> Result<String, CaptureError> {
    if !valid_prefix(prefix) {
        return Err(CaptureError::Unsupported);
    }
    if before.len() > MAX_SOURCE - prefix.len() {
        return Err(CaptureError::Limit);
    }
    let first = before
        .lines()
        .find(|line| !line.trim().is_empty() && !line.starts_with("-- "));
    if first != Some(MARKER)
        || before.lines().any(|line| line.contains('\r'))
        || before.matches("DISABLED_REASON_PREFIX").count() != 2
        || !before.contains("DISABLED_REASON_PREFIX .. ")
    {
        return Err(CaptureError::Unsupported);
    }
    let offset = before.find(MARKER).ok_or(CaptureError::Unsupported)? + MARKER.len() - 1;
    let mut after = before.to_owned();
    after.insert_str(offset, prefix);
    Ok(after)
}

pub(super) fn reason_line(ws: &Workspace, saved: &ComponentCapture) -> Result<u32, CaptureError> {
    let target = saved.picked_action().ok_or(CaptureError::Denied)?;
    let report = ws
        .explain_row(saved.owner(), target, false)
        .map_err(|_| CaptureError::Denied)?;
    let declared = report.get("declared").ok_or(CaptureError::Denied)?;
    let display = declared.get("reason_display").ok_or(CaptureError::Denied)?;
    if declared
        .get("action")
        .and_then(|a| a.get("enabled"))
        .and_then(Data::as_bool)
        != Some(false)
        || display.get("key").and_then(Data::as_str) != Some("disabled_reason_prefix")
    {
        return Err(CaptureError::Denied);
    }
    let line = display
        .get("source_line")
        .and_then(Data::as_i64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or(CaptureError::Denied)?;
    Ok(line)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
