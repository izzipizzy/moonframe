//! Width messages stand in for native layout here.
use {
    crate::{Edit, Preview, Result, select},
    moonframe_core::{Data, Node, Workspace},
    serde_json::{Value, json},
    std::fs,
};

const OWNER: &str = "explorer#files";
const FILE: &str = "mods/explorer/main.luau";
const SOURCE: &str = include_str!("../../../../app/mods/explorer/main.luau");
const BEFORE: &str = "(state.paneWidth or 0) >= 0";
const AFTER: &str = "(state.paneWidth or 0) >= SIZE_MIN_WIDTH";

fn open(source: &str) -> Result<Preview> {
    let root = tempfile::tempdir()?;
    let path = root.path();
    fs::create_dir_all(path.join("mods/explorer"))?;
    fs::create_dir(path.join("components"))?;
    fs::write(path.join(FILE), source)?;
    fs::write(
        path.join("components/file-icon.luau"),
        include_str!("../../../../app/components/file-icon.luau"),
    )?;
    fs::write(
        path.join("style.luau"),
        include_str!("../../../../app/style.luau"),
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
    let target = select(&mut ws, OWNER, "explorer.select", "/sample/main.rs")?;
    Ok(Preview::new(root, ws, OWNER, target))
}

fn selected_size(live: &Preview) -> Result<bool> {
    let list = live.ws.list(OWNER, "tree").ok_or("missing file list")?;
    let [node @ Node::Stack(row)] = list.rows.as_slice() else {
        return Err("expected one file row".into());
    };
    if !row.selected
        || node.semantic_action() != Some(&live.target)
        || !live.ws.problems().is_empty()
    {
        return Err("selected row changed or view failed".into());
    }
    Ok(row
        .children
        .iter()
        .any(|n| matches!(n, Node::Text(t) if t.text == "12 KB")))
}

fn sample(live: &mut Preview) -> Result<Value> {
    selected_size(live)?;
    let mut sizes = [false; 3];
    for (shown, width) in sizes.iter_mut().zip([239., 240., 241.]) {
        live.ws.send(
            OWNER,
            OWNER,
            Data::map([("pane", Data::Bool(true)), ("width", Data::Number(width))]),
        );
        *shown = selected_size(live)?;
    }
    Ok(json!(sizes))
}

pub(crate) fn cycle() -> Result<Value> {
    if SOURCE.matches(AFTER).count() != 1 {
        return Err("expected a unique pane rule".into());
    }
    let original = SOURCE.replace(AFTER, BEFORE);
    let mut live = open(&original)?;
    let explanation = live.explain(false)?;
    let (sizes, mut isolated) = Edit {
        grants: &[moonframe_core::CaptureGrant {
            owner: OWNER,
            inputs: &["files"],
        }],
        file: FILE,
        original: &original,
        candidate: SOURCE,
    }
    .run(&mut live, open, sample, [
        json!([true, true, true]),
        json!([false, true, true]),
    ])?;
    Ok(json!({
        "version":1, "owner":OWNER,"selected":live.target.id, "explanation":explanation,
        "change":{"file":FILE,"from":BEFORE,"to":AFTER},
        "intercepted_requests":{
            "live":live.effects.len() + live.ws.take_outbox().len(),
            "preview":isolated.effects.len() + isolated.ws.take_outbox().len()
        },
        "simulated_width_pt":[239,240,241],
        "size_visible":sizes,
        "stale_action_rejected_after_apply_and_undo":true
    }))
}

#[cfg(test)]
mod tests {
    use {
        crate::{
            Edit, Result,
            explorer::{AFTER, BEFORE, FILE, OWNER, SOURCE, cycle, open, sample},
        },
        std::fs,
    };

    #[test]
    fn preview_matches_apply_and_undo_restores_selected_row() -> Result<()> {
        cycle()?;
        Ok(())
    }

    #[test]
    fn broken_preview_and_diverged_source_leave_live_selection_alone() -> Result<()> {
        let mut live = open(SOURCE)?;
        assert!(open("return {").is_err());
        assert!(live.reload(FILE, "stale", "return {").is_err());
        assert_eq!(fs::read_to_string(live.root.path().join(FILE))?, SOURCE);
        assert_eq!(sample(&mut live)?, serde_json::json!([false, true, true]));
        Ok(())
    }

    #[test]
    fn a_migration_failure_still_undoes_the_edit_after_capture_passes() -> Result<()> {
        let original = SOURCE.replace(AFTER, BEFORE);
        let mut live = open(&original)?;
        let revision = live.revision()?;
        let candidate = SOURCE.replace(
            "open = previous and previous.open or {}",
            r#"open = if previous then error("previous state rejected") else {}"#,
        );
        assert_ne!(candidate, SOURCE);
        let result = Edit {
            grants: &[moonframe_core::CaptureGrant {
                owner: OWNER,
                inputs: &["files"],
            }],
            file: FILE,
            original: &original,
            candidate: &candidate,
        }
        .run(&mut live, open, sample, [
            serde_json::json!([true, true, true]),
            serde_json::json!([false, true, true]),
        ]);
        assert!(result.is_err());
        assert_ne!(live.revision()?, revision);
        assert_eq!(fs::read_to_string(live.root.path().join(FILE))?, original);
        assert_eq!(sample(&mut live)?, serde_json::json!([true, true, true]));
        Ok(())
    }
}
