//! Transition ownership within one mounted list.

use {
    crate::{List, Node, SemanticAction},
    std::collections::HashMap,
};

/// The root of a row's motion path. Scope it to the drawing instance and
/// list mount, then append descendant identities within that row. Never
/// retain a click payload or infer keyboard focus from a matching key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowTransitionKey<'a> {
    /// Retargeting a keyed control also resets its motion.
    Explicit {
        key: &'a str,
        semantic: Option<&'a SemanticAction>,
    },
    Semantic(&'a SemanticAction),
}

impl<'a> RowTransitionKey<'a> {
    fn of(row: &'a Node) -> Option<Self> {
        let semantic = row.semantic_action();
        if let Node::Stack(stack) = row
            && let Some(key) = stack.key.as_deref()
        {
            return Some(Self::Explicit { key, semantic });
        }
        semantic.map(Self::Semantic)
    }

    // Distinct actions cannot rescue duplicate explicit sibling keys.
    fn sibling(self) -> Self {
        match self {
            Self::Explicit { key, .. } => Self::Explicit {
                key,
                semantic: None,
            },
            Self::Semantic(_) => self,
        }
    }
}

impl List {
    /// One key per built row, in `rows` order. Check uniqueness across the
    /// entire buffer before clipping, even if only one duplicate is visible.
    /// A missing or ambiguous key means start fresh, including descendants.
    /// Drop history for rows absent from the next mount set.
    pub fn transition_keys(&self) -> impl ExactSizeIterator<Item = Option<RowTransitionKey<'_>>> {
        let keys = self.rows.iter().map(RowTransitionKey::of);
        let mut unique = HashMap::new();
        for key in keys.clone().flatten() {
            unique
                .entry(key.sibling())
                .and_modify(|one| *one = false)
                .or_insert(true);
        }
        keys.map(move |key| key.filter(|key| unique.get(&key.sibling()) == Some(&true)))
    }
}
