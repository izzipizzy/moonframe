//! A complete edit cycle on real Luau in private temporary roots. No host
//! runs the outbox. The width messages stand in for native layout here.
use {
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, Data, Node, SemanticAction, Workspace,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::fs,
    tempfile::TempDir,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OWNER: &str = "explorer#files";
const FILE: &str = "mods/explorer/main.luau";
const SOURCE: &str = include_str!("../../../app/mods/explorer/main.luau");
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};
const BEFORE: &str = "(state.paneWidth or 0) >= 0";
const AFTER: &str = "(state.paneWidth or 0) >= 240";

struct Preview {
    root: TempDir,
    ws: Workspace,
    target: SemanticAction,
}

impl Preview {
    fn open(source: &str) -> Result<Self> {
        let root = tempfile::tempdir()?;
        let path = root.path();
        fs::create_dir_all(path.join("mods/explorer"))?;
        fs::create_dir(path.join("components"))?;
        fs::write(path.join(FILE), source)?;
        fs::write(
            path.join("components/file-icon.luau"),
            include_str!("../../../app/components/file-icon.luau"),
        )?;
        fs::write(
            path.join("style.luau"),
            include_str!("../../../app/style.luau"),
        )?;
        fs::write(
            path.join("main.luau"),
            r#"return mod {
            view=function() return ui.mount { "explorer",id="files",props={framed=true,id="files"} } end
        }"#,
        )?;
        let mut ws = Workspace::open(path, false);
        let file = Data::map([
            ("name", Data::from("main.rs")),
            ("dir", Data::Bool(false)),
            ("ignored", Data::Bool(false)),
            ("size", Data::Integer(12000)),
        ]);
        ws.set_host(
            "files",
            Data::map([
                ("root", Data::from("sample")),
                ("path", Data::from("/sample")),
                ("available", Data::Bool(true)),
                ("dirs", Data::map([("", Data::List(vec![file]))])),
            ]),
        );
        if !ws.problems().is_empty() {
            return Err(format!("preview failed: {:?}", ws.problems()).into());
        }
        ws.trace_view(OWNER, true);
        let catalog = ws.view_actions(OWNER, SCOPE)?;
        let target = catalog
            .actions
            .into_iter()
            .find(|item| {
                item.target.action == "explorer.select"
                    && item.target.id == "/sample/main.rs"
                    && !item.selected
            })
            .ok_or("file unavailable")?
            .target;
        ws.invoke_action(OWNER, SCOPE, &target, &catalog.revision)?;
        Ok(Self { root, ws, target })
    }

    fn selected_size(&self) -> Result<bool> {
        let list = self.ws.list(OWNER, "tree").ok_or("missing file list")?;
        let [node @ Node::Stack(row)] = list.rows.as_slice() else {
            return Err("expected one file row".into());
        };
        if !row.selected
            || node.semantic_action() != Some(&self.target)
            || !self.ws.problems().is_empty()
        {
            return Err("selected row changed or view failed".into());
        }
        Ok(row
            .children
            .iter()
            .any(|n| matches!(n, Node::Text(t) if t.text == "12 KB")))
    }

    fn sample(&mut self) -> Result<[bool; 3]> {
        let mut sizes = [false; 3];
        for (shown, width) in sizes.iter_mut().zip([239., 240., 241.]) {
            self.ws.send(
                OWNER,
                OWNER,
                Data::map([("pane", Data::Bool(true)), ("width", Data::Number(width))]),
            );
            *shown = self.selected_size()?;
        }
        Ok(sizes)
    }

    fn reload(&mut self, expected: &str, next: &str) -> Result<()> {
        let file = self.root.path().join(FILE);
        if fs::read_to_string(&file)? != expected {
            return Err("unexpected source revision".into());
        }
        let revision = self.ws.view_actions(OWNER, SCOPE)?.revision;
        fs::write(file, next)?;
        self.ws.reload();
        // Check selection before delivering even one more input.
        self.selected_size()?;
        if self.ws.invoke_action(OWNER, SCOPE, &self.target, &revision) != Err(ActionError::Stale) {
            return Err("old action revision survived reload".into());
        }
        Ok(())
    }
}

fn cycle() -> Result<Value> {
    if SOURCE.matches(AFTER).count() != 1 {
        return Err("expected a unique pane rule".into());
    }
    let original = SOURCE.replace(AFTER, BEFORE);
    let mut live = Preview::open(&original)?;
    let before = live.sample()?;
    let explanation = to_json(&live.ws.explain_row(OWNER, &live.target, false)?);
    if explanation["observed"]["selected"] != true
        || explanation["observed"]["owner_has_error"] != false
    {
        return Err("explanation disagrees with selected row".into());
    }
    let mut isolated = Preview::open(SOURCE)?;
    let preview = isolated.sample()?;
    if before != [true; 3] || preview != [false, true, true] {
        return Err("unexpected size visibility".into());
    }
    live.reload(&original, SOURCE)?;
    let applied = live.sample()?;
    live.reload(SOURCE, &original)?;
    let undone = live.sample()?;
    if before != undone || applied != preview {
        return Err("live and isolated results diverged".into());
    }
    Ok(json!({
        "version":1, "owner":OWNER,"selected":live.target.id, "explanation":explanation,
        "change":{"file":FILE,"from":BEFORE,"to":AFTER},
        "intercepted_requests":{"live":live.ws.take_outbox().len(),"preview":isolated.ws.take_outbox().len()},
        "simulated_width_pt":[239,240,241],
        "size_visible":{"before":before,"preview":preview,"applied":applied,"undone":undone},
        "stale_action_rejected_after_apply_and_undo":true
    }))
}

fn main() -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&cycle()?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use {
        crate::{FILE, Preview, SOURCE, cycle},
        std::fs,
    };

    #[test]
    fn preview_matches_apply_and_undo_restores_selected_row() {
        cycle().unwrap();
    }

    #[test]
    fn broken_preview_and_diverged_source_leave_live_selection_alone() {
        let mut live = Preview::open(SOURCE).unwrap();
        assert!(Preview::open("return {").is_err());
        assert!(live.reload("stale", "return {").is_err());
        assert_eq!(
            fs::read_to_string(live.root.path().join(FILE)).unwrap(),
            SOURCE
        );
        assert_eq!(live.sample().unwrap(), [false, true, true]);
    }
}
