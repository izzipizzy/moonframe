//! The operating projection of one owner's named clicks. Keep the argument
//! list closed: a client chooses a target, never a message or destination.
use {
    crate::{Acting, Action, Data, SemanticAction, ViewAct, Workspace},
    std::{collections::HashSet, fmt},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPermission {
    Read,
    Operate,
}

/// Supplied by the host, never deserialized from a caller's request.
#[derive(Clone, Copy, Debug)]
pub struct ActionScope<'a> {
    /// None for app providers, otherwise the loader's miniapp namespace.
    pub namespace: Option<&'a str>,
    pub permission: ActionPermission,
}

impl ActionScope<'_> {
    pub fn reaches(self, owner: &str) -> bool {
        self.namespace.is_none_or(|namespace| {
            owner
                .strip_prefix(namespace)
                .is_some_and(|rest| rest.starts_with(':'))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    // keep-sorted start
    Ambiguous,
    Disabled,
    Missing,
    Stale,
    Truncated,
    Unauthorized,
    Unsupported,
    // keep-sorted end
}

impl ActionError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ambiguous => "ambiguous",
            Self::Disabled => "disabled",
            Self::Missing => "missing",
            Self::Stale => "stale",
            Self::Truncated => "truncated",
            Self::Unauthorized => "unauthorized",
            Self::Unsupported => "unsupported",
        }
    }
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for ActionError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewAction {
    pub target: SemanticAction,
    pub selected: bool,
    pub disabled: bool,
    pub ambiguous: bool,
    pub supported: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionCatalog {
    pub owner: String,
    pub revision: String,
    pub permission: ActionPermission,
    pub actions: Vec<ViewAction>,
}

impl ActionCatalog {
    /// Allowlist shared by the JSON example and the provider capability.
    pub fn data(&self) -> Data {
        let actions = self
            .actions
            .iter()
            .map(|item| {
                Data::map([
                    ("action", Data::from(item.target.action.as_str())),
                    ("id", Data::from(item.target.id.as_str())),
                    ("selected", Data::Bool(item.selected)),
                    ("disabled", Data::Bool(item.disabled)),
                    ("ambiguous", Data::Bool(item.ambiguous)),
                    ("supported", Data::Bool(item.supported)),
                ])
            })
            .collect();
        Data::map([
            ("owner", Data::from(self.owner.as_str())),
            ("revision", Data::from(self.revision.as_str())),
            (
                "permission",
                Data::from(match self.permission {
                    ActionPermission::Read => "read",
                    ActionPermission::Operate => "operate",
                }),
            ),
            ("actions", Data::List(actions)),
        ])
    }
}

impl Workspace {
    /// Only this owner, even when its view mounts another authorized owner.
    pub fn view_actions(
        &self,
        owner: &str,
        scope: ActionScope<'_>,
    ) -> Result<ActionCatalog, ActionError> {
        if !scope.reaches(owner) {
            return Err(ActionError::Unauthorized);
        }
        let slot = self.slot(owner).ok_or(ActionError::Missing)?;
        if slot.error().is_some() {
            return Err(ActionError::Stale);
        }
        let tree = self
            .view_tree(owner, &|name| name == owner, &|_, _| None)
            .map_err(|_| ActionError::Missing)?;
        if tree.truncated {
            return Err(ActionError::Truncated);
        }
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        for target in tree.nodes.iter().filter_map(|node| node.semantic.as_ref()) {
            if !seen.insert(target) {
                duplicates.insert(target.clone());
            }
        }
        let actions = tree
            .nodes
            .into_iter()
            .filter_map(|node| {
                let target = node.semantic?;
                Some(ViewAction {
                    ambiguous: duplicates.contains(&target),
                    target,
                    selected: node.selected,
                    disabled: node.disabled,
                    supported: node.local_message,
                })
            })
            .collect();
        Ok(ActionCatalog {
            owner: owner.to_owned(),
            revision: slot.action_revision(owner),
            permission: scope.permission,
            actions,
        })
    }

    /// For hosts with their own click dispatcher. Use immediately, in the
    /// same window job, with view_act restricted to this owner.
    pub fn checked_action_reference(
        &self,
        owner: &str,
        scope: ActionScope<'_>,
        target: &SemanticAction,
        revision: &str,
    ) -> Result<String, ActionError> {
        if scope.permission != ActionPermission::Operate {
            return Err(ActionError::Unauthorized);
        }
        let catalog = self.view_actions(owner, scope)?;
        if catalog.revision != revision {
            return Err(ActionError::Stale);
        }
        let item = catalog
            .actions
            .iter()
            .find(|item| &item.target == target)
            .ok_or(ActionError::Missing)?;
        if item.ambiguous {
            return Err(ActionError::Ambiguous);
        }
        if item.disabled {
            return Err(ActionError::Disabled);
        }
        if !item.supported {
            return Err(ActionError::Unsupported);
        }
        Ok(target.reference(owner))
    }

    /// Dispatch the current local click. Success means dispatched, without
    /// promising completion of any effects requested by the mod's update.
    pub fn invoke_action(
        &mut self,
        owner: &str,
        scope: ActionScope<'_>,
        target: &SemanticAction,
        revision: &str,
    ) -> Result<(), ActionError> {
        let reference = self.checked_action_reference(owner, scope, target, revision)?;
        let click = self
            .view_act(owner, &|name| name == owner, &reference, &ViewAct::Click)
            .map_err(|_| ActionError::Stale)?;
        let Acting::Send {
            action: action @ Action::Send { to: None, .. },
            ..
        } = click
        else {
            return Err(ActionError::Unsupported);
        };
        self.dispatch(owner, &action);
        Ok(())
    }
}
