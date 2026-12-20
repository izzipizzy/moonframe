//! What a view's reader notes without refusing: deprecated keys always,
//! and in a strict read, classes and states no rule styles.

use crate::{ViewLevel, diagnostic, node::read::*};

impl Tree<'_> {
    /// Notes each deprecated key the element still takes.
    pub(super) fn deprecated(&mut self, kind: Element, fields: &Fields) {
        let keys = diagnostic::deprecated(kind.name(), fields.keys());
        for (key, replacement) in keys {
            let error = fields
                .cx()
                .key(key)
                .fail(format!("`{key}` is deprecated"))
                .with(|detail| {
                    detail.level = ViewLevel::Deprecated;
                    detail.line = fields.line();
                    detail.suggestion = Some(format!("use `{replacement}`"));
                });
            self.problems.push(error);
        }
    }

    /// Check raw names even on malformed nodes. Only missing rules need
    /// an owned name and a rendered path. Keep notes after broken children.
    pub(super) fn used(&mut self, fields: &Fields) {
        let Some((sheet, notes)) = &mut self.strict else {
            return;
        };
        let rules = [&sheet.rules, &sheet.components];
        let mut missing = |key: &str, value: &str| {
            notes.push(fields.cx().fail("").with(|detail| {
                detail.line = fields.line();
                detail.at = format!("{}.{key}", detail.at);
                detail.problem = format!("no rule styles the {key} `{value}`");
                detail.key = Some(key.to_owned());
                detail.value = Some(value.to_owned());
                detail.level = ViewLevel::Strict;
                detail.suggestion = Some(
                    "add a rule for it in style.luau (or the mod's `styles`), or drop it"
                        .to_owned(),
                );
            }));
        };
        let mut class = |name: &str| {
            if !rules.iter().any(|rules| rules.styles_class(name)) {
                missing("class", name);
            }
        };
        match fields.raw("class") {
            Some(Value::String(names)) => {
                for name in String::from_utf8_lossy(&names.as_bytes()).split_whitespace() {
                    class(name);
                }
            },
            Some(names) if crate::read::is_table_like(names) => {
                let _ = crate::read::visit_sequence(names, |_, item| {
                    if let Value::String(name) = item {
                        class(&String::from_utf8_lossy(&name.as_bytes()));
                    }
                    Ok(())
                });
            },
            _ => {},
        }
        if let Some(Value::String(state)) = fields.raw("state") {
            let bytes = state.as_bytes();
            let name = String::from_utf8_lossy(&bytes);
            if !rules.iter().any(|rules| rules.styles_state(&name)) {
                missing("state", &name);
            }
        }
    }

    pub(super) fn unstyled(&mut self) {
        if let Some((_, mut notes)) = self.strict.take() {
            self.problems.append(&mut notes);
        }
    }

    /// Keep each captured row's strict notes with its other diagnostics.
    pub(super) fn drain_row_problems(
        &mut self,
        problems_start: usize,
        notes_start: usize,
    ) -> Vec<Error> {
        let mut problems = self.problems.split_off(problems_start);
        if let Some((_, notes)) = &mut self.strict {
            problems.extend(notes.drain(notes_start..));
        }
        problems
    }
}
