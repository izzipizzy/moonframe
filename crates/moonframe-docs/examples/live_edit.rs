//! Exercise real Luau in private temporary roots. No host runs the outbox.
// keep-sorted start
#[path = "live_edit/conversation.rs"]
mod conversation;
#[path = "live_edit/explorer.rs"]
mod explorer;
// keep-sorted end

use {
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, CaptureGrant, SemanticAction, Workspace,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{fs, io::Write},
    tempfile::{NamedTempFile, TempDir},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn select(ws: &mut Workspace, owner: &str, action: &str, id: &str) -> Result<SemanticAction> {
    if !ws.problems().is_empty() {
        return Err(format!("preview failed: {:?}", ws.problems()).into());
    }
    ws.trace_view(owner, true);
    let catalog = ws.view_actions(owner, SCOPE)?;
    let target = catalog
        .actions
        .into_iter()
        .find(|item| item.target.action == action && item.target.id == id && !item.selected)
        .ok_or("action unavailable")?
        .target;
    ws.invoke_action(owner, SCOPE, &target, &catalog.revision)?;
    Ok(target)
}

struct Preview {
    root: TempDir,
    ws: Workspace,
    owner: &'static str,
    target: SemanticAction,
    effects: Vec<Value>,
}

impl Preview {
    fn new(root: TempDir, mut ws: Workspace, owner: &'static str, target: SemanticAction) -> Self {
        let effects = ws.take_outbox().into_iter().map(|(target, sender, msg)| {
            json!({"target":target,"sender":sender,"message":to_json(&msg)})
        }).collect();
        Self {
            root,
            ws,
            owner,
            target,
            effects,
        }
    }

    fn explain(&self, private: bool) -> Result<Value> {
        let mut explanation = to_json(&self.ws.explain_row(self.owner, &self.target, private)?);
        let observed = &mut explanation["observed"];
        if observed["selected"] != true || observed["owner_has_error"] != false {
            return Err("explanation disagrees with selected row".into());
        }
        // Never publish a machine-specific temporary path.
        observed["module_path"] = Value::Null;
        Ok(explanation)
    }

    fn reload(&mut self, file: &str, expected: &str, next: &str) -> Result<()> {
        let path = self.root.path().join(file);
        let mut staged = NamedTempFile::new_in(self.root.path())?;
        staged.write_all(next.as_bytes())?;
        if fs::read_to_string(&path)? != expected {
            return Err("unexpected source revision".into());
        }
        staged.persist(path)?;
        self.ws.reload();
        Ok(())
    }

    fn revision(&self) -> Result<String> {
        Ok(self.ws.view_actions(self.owner, SCOPE)?.revision)
    }

    fn check_stale(&mut self, revision: &str) -> Result<()> {
        if self
            .ws
            .invoke_action(self.owner, SCOPE, &self.target, revision)
            != Err(ActionError::Stale)
        {
            return Err("old action revision survived reload".into());
        }
        Ok(())
    }
}

struct Edit<'a> {
    grants: &'a [CaptureGrant<'a>],
    file: &'static str,
    original: &'a str,
    candidate: &'a str,
}

impl Edit<'_> {
    fn run(
        &self,
        live: &mut Preview,
        open: fn(&str) -> Result<Preview>,
        sample: fn(&mut Preview) -> Result<Value>,
        [baseline, changed]: [Value; 2],
    ) -> Result<(Value, Preview)> {
        let before = sample(live)?;
        if before != baseline {
            return Err("isolated baseline disagrees with live view or fixture".into());
        }
        let mut isolated = open(self.candidate)?;
        let preview = sample(&mut isolated)?;
        if preview != changed || preview == before {
            return Err("unexpected preview result".into());
        }
        for &grant in self.grants {
            let capture = |ws: &Workspace| {
                let revision = ws.component_revision(grant.owner, grant)?;
                ws.capture_component(grant.owner, &revision, grant)
            };
            let current = capture(&live.ws)?;
            if !current.replay()?.matches {
                return Err("live draw cannot be reproduced".into());
            }
            let candidate = capture(&isolated.ws)?;
            if !current.matches_candidate(&candidate)? {
                return Err("candidate disagrees with captured inputs".into());
            }
        }
        let revision = live.revision()?;
        live.reload(self.file, self.original, self.candidate)?;
        // A bad live draw can break inspection too. Defer errors until after undo.
        let stale_after_apply = live.check_stale(&revision);
        let applied = sample(live);
        let edited_revision = live.revision();
        live.reload(self.file, self.candidate, self.original)?;
        let stale_after_undo = edited_revision.and_then(|revision| live.check_stale(&revision));
        let undone = sample(live)?;
        if undone != before
            || fs::read_to_string(live.root.path().join(self.file))? != self.original
        {
            return Err("undo did not restore baseline".into());
        }
        let applied = applied?;
        stale_after_apply?;
        stale_after_undo?;
        if applied != preview {
            return Err("live and isolated results diverged".into());
        }
        Ok((
            json!({"before":before,"preview":preview,"applied":applied,"undone":undone}),
            isolated,
        ))
    }
}

fn main() -> Result<()> {
    let mut result = explorer::cycle()?;
    result["conversation"] = conversation::cycle()?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
