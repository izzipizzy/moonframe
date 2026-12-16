//! A host-selected literal in a trusted, versioned component. The public
//! keys are labels for choices, never fragments of Luau.
use {
    crate::window_agent::proposal::site::{Change, Pick, SiteEdit},
    moonframe_core::{
        CaptureError, CaptureGrant, ComponentCapture, MAX_SOURCE, SemanticAction, Weight, Workspace,
    },
    std::{collections::BTreeMap, ops::Range},
};

#[derive(Clone, Copy)]
pub enum SiteField {
    Label,
    Weight,
}

impl SiteField {
    fn accepts(self, value: &str) -> bool {
        match self {
            Self::Label => {
                value.len() <= 96
                    && !value.trim().is_empty()
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" -:.,!?".contains(&b))
            },
            Self::Weight => Weight::NAMES.contains(&value),
        }
    }
}

fn key(value: &str) -> bool {
    (1..=48).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

pub struct SiteGrant {
    name: String,
    source: String,
    target: SemanticAction,
    pub(in crate::window_agent) site: String,
    pub(in crate::window_agent) field: SiteField,
    pub(in crate::window_agent) choices: BTreeMap<String, String>,
    range: Range<usize>,
    line: u32,
}

impl SiteGrant {
    /// The host approves the complete program and identifies a unique
    /// trimmed line containing one plain double-quoted display literal.
    /// Authorize only public site and choice keys. Values stay private.
    pub fn new(
        name: &str,
        source: &str,
        target: SemanticAction,
        site: &str,
        field: SiteField,
        statement: &str,
        choices: &[(&str, &str)],
    ) -> Result<Self, CaptureError> {
        if source.len() > MAX_SOURCE || choices.len() > 16 {
            return Err(CaptureError::Limit);
        }
        if name.is_empty()
            || !key(site)
            || target.id.is_empty()
            || target.action.is_empty()
            || choices.is_empty()
            || statement.is_empty()
            || statement.contains(['\r', '\n', '\\'])
            || statement.trim_start().starts_with("--")
            || statement.matches('"').count() != 2
        {
            return Err(CaptureError::Unsupported);
        }
        let statement = statement.trim();
        let mut lines = source
            .split('\n')
            .enumerate()
            .filter(|(_, s)| s.trim() == statement);
        let (index, text) = lines.next().ok_or(CaptureError::Missing)?;
        if lines.next().is_some() {
            return Err(CaptureError::Denied);
        }
        let line = u32::try_from(index + 1).map_err(|_| CaptureError::Limit)?;
        let offset = source
            .split_inclusive('\n')
            .take(index)
            .map(str::len)
            .sum::<usize>();
        let start = text.find('"').ok_or(CaptureError::Unsupported)? + offset + 1;
        let end = text.rfind('"').ok_or(CaptureError::Unsupported)? + offset;
        let range = start..end;
        let original = source.get(range.clone()).ok_or(CaptureError::Unsupported)?;
        if !field.accepts(original) {
            return Err(CaptureError::Unsupported);
        }
        let mut allowed = BTreeMap::new();
        for &(id, value) in choices {
            if !key(id)
                || !field.accepts(value)
                || value == original
                || source.len() - original.len() + value.len() > MAX_SOURCE
                || allowed.insert(id.to_owned(), value.to_owned()).is_some()
            {
                return Err(CaptureError::Unsupported);
            }
        }
        Ok(Self {
            name: name.into(),
            source: source.into(),
            target,
            site: site.into(),
            field,
            choices: allowed,
            range,
            line,
        })
    }

    pub(in crate::window_agent) fn propose(
        &self,
        ws: &Workspace,
        saved: &ComponentCapture,
        grant: CaptureGrant<'_>,
        choice: &str,
    ) -> Result<SiteEdit, CaptureError> {
        if saved.picked_action() != Some(&self.target) {
            return Err(CaptureError::Denied);
        }
        let replacement = self.choices.get(choice).ok_or(CaptureError::Unsupported)?;
        let pick = Pick::check(ws, saved, grant, &self.name, &self.source, Some(self.line))?;
        let original = self
            .source
            .get(self.range.clone())
            .ok_or(CaptureError::Unsupported)?
            .to_owned();
        let mut after = self.source.clone();
        after.replace_range(self.range.clone(), replacement);
        Ok(SiteEdit {
            reporter: None,
            pick,
            before: self.source.clone(),
            after,
            change: Change::Literal {
                site: self.site.clone(),
                field: self.field,
                original,
                replacement: replacement.clone(),
            },
            undo: false,
        })
    }
}
