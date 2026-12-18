//! Small offline vocabulary. A number must refer to a gap or
//! breakpoint, and a conflicting or unrecognized instruction fails closed.
use crate::edit::{Layout, Spec, Tone, Weight};

const HELP: &str = "Try “below when narrow”, “before the title”, “hide below 240”, “bold accent” or “gap 6”. You can also use the inspector.";

const CONNECTORS: &[&str] = &[
    // keep-sorted start
    "a",
    "all",
    "always",
    "an",
    "and",
    "as",
    "at",
    "be",
    "can",
    "change",
    "color",
    "colour",
    "detail",
    "details",
    "every",
    "file",
    "filename",
    "filenames",
    "files",
    "for",
    "if",
    "in",
    "is",
    "it",
    "keep",
    "label",
    "labels",
    "line",
    "make",
    "message",
    "messages",
    "move",
    "name",
    "names",
    "of",
    "on",
    "only",
    "pane",
    "please",
    "point",
    "points",
    "pt",
    "put",
    "row",
    "rows",
    "set",
    "sidebar",
    "size",
    "sizes",
    "subject",
    "subjects",
    "than",
    "the",
    "them",
    "then",
    "time",
    "times",
    "timestamp",
    "timestamps",
    "title",
    "titles",
    "to",
    "tone",
    "use",
    "weight",
    "when",
    "width",
    "widths",
    "with",
    "you",
    // keep-sorted end
];

fn set<T: PartialEq>(slot: &mut Option<T>, value: T) -> Result<(), String> {
    if slot.as_ref().is_some_and(|old| old != &value) {
        return Err("Choose one option per property.".into());
    }
    *slot = Some(value);
    Ok(())
}

fn number(word: &str) -> Option<u32> {
    word.strip_suffix("pt").unwrap_or(word).parse().ok()
}

pub(super) fn propose(current: Spec, words: &[&str], request: &str) -> Result<Spec, String> {
    if !request
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c.is_whitespace() || ".,!?:".contains(c))
        || request
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0] == b'.' && pair[1].is_ascii_digit())
    {
        return Err(HELP.into());
    }

    let (mut layout, mut weight, mut tone) = (None, None, None);
    let (mut minimum, mut gap) = (None, None);
    let (mut stack, mut narrow, mut show, mut hide) = (false, false, false, false);
    let mut qualifier = None;

    for (index, &word) in words.iter().enumerate() {
        let next = words.get(index + 1).copied();
        match word {
            "show" | "visible" | "display" => show = true,
            "hide" | "hidden" | "remove" => hide = true,
            "narrow" | "narrower" | "smaller" | "small" | "compact" | "tight" => narrow = true,
            "below" | "under" if next.and_then(number).is_none() => stack = true,
            "stack" | "stacked" | "beneath" | "underneath" | "second" => stack = true,
            "before" | "first" | "left" => set(&mut layout, Layout::Before)?,
            "inline" | "after" | "right" | "last" | "beside" => set(&mut layout, Layout::Inline)?,
            "adaptive" | "responsive" => set(&mut layout, Layout::Adaptive)?,
            "normal" | "regular" => set(&mut weight, Weight::Normal)?,
            "bold" => set(&mut weight, Weight::Bold)?,
            "semibold" => set(&mut weight, Weight::Semibold)?,
            "accent" | "accented" => set(&mut tone, Tone::Accent)?,
            "muted" | "mute" => set(&mut tone, Tone::Muted)?,
            "default" => set(&mut tone, Tone::Default)?,
            "gap" | "spacing" | "minimum" | "breakpoint" | "threshold" | "below" | "under"
            | "from" => qualifier = Some(word),
            "at" | "than" if qualifier.is_none() => qualifier = Some(word),
            _ if CONNECTORS.contains(&word) => {},
            _ => {
                let n = number(word).ok_or(HELP)?;
                match (qualifier.take(), next) {
                    (Some("gap" | "spacing"), _) | (None, Some("gap" | "spacing")) => {
                        set(&mut gap, n)?
                    },
                    (Some(_), _) => set(&mut minimum, n)?,
                    _ => return Err(HELP.into()),
                }
            },
        }
    }

    if (hide && show)
        || (gap.is_none() && words.iter().any(|w| matches!(*w, "gap" | "spacing")))
        || (minimum.is_none()
            && words
                .iter()
                .any(|w| matches!(*w, "minimum" | "breakpoint" | "threshold" | "from")))
    {
        return Err(HELP.into());
    }
    narrow |= minimum.is_some();
    if hide {
        set(
            &mut layout,
            if narrow {
                Layout::Hide
            } else {
                Layout::Hidden
            },
        )?;
    }
    if stack {
        set(
            &mut layout,
            if narrow {
                Layout::Adaptive
            } else {
                Layout::Below
            },
        )?;
    }
    if show && layout.is_none() {
        layout = Some(if minimum.is_some() {
            Layout::Hide
        } else {
            Layout::Inline
        });
    }
    if layout.is_none() && minimum.is_none() && weight.is_none() && tone.is_none() && gap.is_none()
    {
        return Err(HELP.into());
    }
    let layout = layout.unwrap_or(current.layout);
    if minimum.is_some() && !matches!(layout, Layout::Hide | Layout::Adaptive) {
        return Err("Choose “hide below” or “stack below” for a breakpoint.".into());
    }
    Spec {
        layout,
        minimum: minimum.unwrap_or(current.minimum),
        weight: weight.unwrap_or(current.weight),
        tone: tone.unwrap_or(current.tone),
        gap: gap.unwrap_or(current.gap),
    }
    .validate()
}
