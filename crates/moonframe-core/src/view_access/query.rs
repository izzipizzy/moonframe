//! Watch a single public target across host updates. No workspace registration,
//! queued history, timers or renderer hooks.
use crate::{
    ActionError, ActionPermission, ActionScope, Data, SemanticAction, ViewAction, Workspace,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSnapshot {
    pub owner: String,
    pub revision: String,
    pub permission: ActionPermission,
    pub item: ViewAction,
}

impl ActionSnapshot {
    pub fn data(&self) -> Data {
        Data::map([
            ("owner", Data::from(self.owner.as_str())),
            ("revision", Data::from(self.revision.as_str())),
            ("permission", Data::from(self.permission.as_str())),
            ("item", self.item.data()),
        ])
    }
}

/// A host-owned cursor. Bound the number per client and drop to unsubscribe.
/// The caller supplies the current grant at every observation.
pub struct ActionSubscription {
    lifetime: Option<u64>,
    last: ActionSnapshot,
}

impl Workspace {
    /// Read one unique control, including disabled and unsupported controls.
    pub fn query_action(
        &self,
        owner: &str,
        scope: ActionScope<'_>,
        target: &SemanticAction,
    ) -> Result<ActionSnapshot, ActionError> {
        let catalog = self.view_actions(owner, scope)?;
        Ok(ActionSnapshot {
            item: catalog.unique(target)?.clone(),
            owner: catalog.owner,
            revision: catalog.revision,
            permission: catalog.permission,
        })
    }

    /// Bind to the discovered owner and revision. The initial snapshot and
    /// cursor cover the same draw, even if an update follows immediately.
    pub fn subscribe_action(
        &self,
        owner: &str,
        scope: ActionScope<'_>,
        target: &SemanticAction,
        revision: &str,
    ) -> Result<(ActionSnapshot, ActionSubscription), ActionError> {
        let slot = self.action_slot(owner, scope)?;
        if slot.action_revision(owner) != revision {
            return Err(ActionError::Stale);
        }
        let initial = self.query_action(owner, scope, target)?;
        let subscription = ActionSubscription {
            lifetime: Some(slot.action_lifetime(owner)),
            last: initial.clone(),
        };
        Ok((initial, subscription))
    }
}

impl ActionSubscription {
    /// Call once after a host update. Unchanged revisions skip the tree walk.
    /// A redraw alone invalidates dispatch tokens but produces no change.
    /// Every error is terminal, even if a matching owner later reappears.
    pub fn observe(
        &mut self,
        ws: &Workspace,
        scope: ActionScope<'_>,
    ) -> Result<Option<&ActionSnapshot>, ActionError> {
        // Restore the lifetime only on success. No error can leave a cursor live.
        let lifetime = self.lifetime.take().ok_or(ActionError::Stale)?;
        let owner = &self.last.owner;
        let slot = ws.action_slot(owner, scope)?;
        if slot.action_lifetime(owner) != lifetime {
            return Err(ActionError::Stale);
        }
        let mut changed = scope.permission != self.last.permission;
        if slot.action_revision(owner) != self.last.revision {
            let next = ws.query_action(owner, scope, &self.last.item.target)?;
            changed |= next.item != self.last.item;
            self.last = next;
        } else {
            self.last.permission = scope.permission;
        }
        self.lifetime = Some(lifetime);
        Ok(changed.then_some(&self.last))
    }
}
