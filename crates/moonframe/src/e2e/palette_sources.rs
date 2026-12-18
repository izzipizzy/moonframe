//! Frozen first submissions for both native test hosts. See plans/pick-7.md
//! for the independent byte comparison with the two archived author diffs.
const BASE: &str = include_str!("../../../../scripts/explorer/authoring/palette/base.luau");
const ACTIONS: &str = include_str!("../../../../scripts/explorer/authoring/palette/actions.patch");
const INLINE: &str = r#"local detail = (command.disabled and command.disabled_reason ~= "" and command.disabled_reason) or command.detail"#;
const POLICY: &str = r#"local UNAVAILABLE = table.freeze({ prefix = "", keepDetail = false })"#;

pub(crate) struct Trial {
    pub arm: &'static str,
    pub starter: String,
    pub candidate: String,
}

// The pinned zero-context patch only inserts and removes whole lines.
// Copy to each hunk's output line and check the removed input verbatim.
fn starter() -> String {
    let mut input = BASE.split_inclusive('\n');
    let mut output = Vec::new();
    for line in ACTIONS.split_inclusive('\n').skip(2) {
        if let Some(header) = line.strip_prefix("@@ ") {
            let (_, range) = header.split_once(" +").expect("output range");
            let (number, _) = range.split_once([',', ' ']).expect("output line");
            let start = number.parse::<usize>().expect("one-based line");
            while output.len() + 1 < start {
                output.push(input.next().expect("hunk within base"));
            }
            assert_eq!(output.len() + 1, start);
        } else if let Some(removed) = line.strip_prefix('-') {
            assert_eq!(input.next(), Some(removed));
        } else {
            output.push(line.strip_prefix('+').expect("added line"));
        }
    }
    output.extend(input);
    output.concat()
}

impl Trial {
    pub(crate) fn ordinary() -> Self {
        let starter = starter();
        let candidate = starter.replace(
            INLINE,
            r#"local detail = command.detail
			local reason = command.disabled_reason
			if command.disabled and reason and reason ~= "" then
				local explanation = `Unavailable: {reason}`
				detail = if detail and detail ~= "" then `{detail} · {explanation}` else explanation
			end"#,
        );
        Self {
            arm: "ordinary",
            starter,
            candidate,
        }
    }

    pub(crate) fn declarative() -> Self {
        let starter = starter()
            .replace("local EXAMPLE:", &format!("{POLICY}\n\nlocal EXAMPLE:"))
            .replace(
                INLINE,
                r#"local detail = command.detail
			local reason = command.disabled and command.disabled_reason
			if reason and reason ~= "" then
				local prefix = if UNAVAILABLE.keepDetail and detail and detail ~= "" then detail .. " · " else ""
				detail = prefix .. UNAVAILABLE.prefix .. reason
			end"#,
            );
        let candidate = starter.replace(
            POLICY,
            r#"local UNAVAILABLE = table.freeze({ prefix = "Unavailable: ", keepDetail = true })"#,
        );
        Self {
            arm: "declarative",
            starter,
            candidate,
        }
    }
}
