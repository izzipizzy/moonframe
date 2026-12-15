//! A closed scenario. Only the checked-in modules run. Recording bytes
//! never choose source files, provider values, actions or destinations.
use {
    crate::{OWNER, Result, app, restore},
    moonframe_core::{Acting, SemanticAction, ViewAct, Workspace},
    moonframe_providers::{from_json, to_json},
    serde_json::{Value, json},
    std::{fs, io::Read, path::Path},
};

const MAX_RECORD: u64 = 32 * 1024;
const MAX_SOURCE: u64 = 256 * 1024;
const SHELL: &str = r#"return mod { view = function() return ui.mount "explorer" end }"#;
const SOURCES: &[&str] = &[
    // keep-sorted start
    "components/empty-state.luau",
    "components/file-icon.luau",
    "components/icon-button.luau",
    "components/pane-frame.luau",
    "components/split-tree.luau",
    "components/status-dot.luau",
    "components/tab-view.luau",
    "mods/editor/main.luau",
    "mods/explorer/main.luau",
    // keep-sorted end
];

fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("explain file exceeds byte limit".into());
    }
    Ok(bytes)
}

// Same change detector as race recordings, per file. Hash the exact
// bytes placed in the temporary workspace, including the mounting shell.
fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("fnv1a64-{hash:016x}")
}

fn stage(root: &Path) -> Result<Value> {
    let mut source = json!({"main.luau":fingerprint(SHELL.as_bytes())});
    fs::write(root.join("main.luau"), SHELL)?;
    for &name in SOURCES {
        let bytes = bounded(&app().join(name), MAX_SOURCE)?;
        let path = root.join(name);
        fs::create_dir_all(path.parent().ok_or("missing module folder")?)?;
        fs::write(path, &bytes)?;
        source[name] = json!(fingerprint(&bytes));
    }
    Ok(source)
}

fn inputs() -> Value {
    let mut root = json!({
        "available":true, "root":"sample", "path":"/sample", "cwd":"/sample",
        "dirs":{"":[{"name":"src","dir":true},{"name":"readme.md","dir":false}]},
        "expanded":{}
    });
    let initial = root.clone();
    root["dirs"]["src"] = json!([{"name":"main.rs","dir":false}]);
    root["expanded"][""] = json!([1]);
    json!({"initial":initial, "expanded":root})
}

fn target(action: &str, path: &str) -> SemanticAction {
    SemanticAction {
        action: format!("explorer.{action}"),
        id: format!("/sample/{path}"),
    }
}

fn invoke(ws: &mut Workspace, target: &SemanticAction) -> Result<()> {
    let Acting::Send { owner, action } = ws
        .view_act(
            OWNER,
            &|name| name == OWNER,
            &target.reference(OWNER),
            &ViewAct::Click,
        )
        .map_err(|_| "expected sidebar click unavailable")?
    else {
        return Err("unexpected sidebar action".into());
    };
    ws.dispatch(&owner, &action);
    Ok(())
}

fn quiet(ws: &mut Workspace) -> Result<()> {
    if !ws.problems().is_empty() || !ws.take_requests().is_empty() || !ws.take_outbox().is_empty() {
        return Err("unexpected workspace error or external request".into());
    }
    Ok(())
}

fn observe(ws: &Workspace, target: &SemanticAction, selected: bool) -> Result<Value> {
    let row = to_json(&ws.explain_row(OWNER, target, false)?);
    if row["observed"]["selected"] != selected {
        return Err("unexpected row selection".into());
    }
    Ok(row)
}

fn run(root: &Path, files: &Value) -> Result<Value> {
    let mut ws = Workspace::open(root, false);
    if !ws.trace_view(OWNER, true) {
        return Err("missing Explorer".into());
    }
    ws.set_host("files", restore(&files["initial"])?);
    quiet(&mut ws)?;
    let expand = target("expand", "src");
    invoke(&mut ws, &expand)?;
    let request = json!({"open":"src","owner":"","query":"","sizes":false});
    let expected = ("files".to_owned(), OWNER.to_owned(), from_json(&request)?);
    if ws.take_outbox() != [expected] {
        return Err("unexpected listing request".into());
    }
    quiet(&mut ws)?;
    ws.set_host("files", restore(&files["expanded"])?);
    quiet(&mut ws)?;
    let select = target("select", "src/main.rs");
    let open = target("open", "readme.md");
    let before = observe(&ws, &select, false)?;
    invoke(&mut ws, &select)?;
    quiet(&mut ws)?;
    let selected = observe(&ws, &select, true)?;
    observe(&ws, &open, false)?;
    if ws.topic("tabs/main/open").is_some() {
        return Err("unexpected tab request before open".into());
    }
    invoke(&mut ws, &open)?;
    quiet(&mut ws)?;
    let opened = observe(&ws, &open, true)?;
    observe(&ws, &select, false)?;
    let tab = json!({"n":1,"kind":"component:markdown-editor","title":"readme.md",
        "props":{"root":"/sample","path":"readme.md"}});
    if ws.topic("tabs/main/open") != Some(&from_json(&tab)?) {
        return Err("unexpected editor intent".into());
    }
    Ok(json!([
        {"action":expand.action,"id":expand.id,"request":request},
        {"action":select.action,"id":select.id,"before":before,"after":selected,"tab_request":null},
        {"action":open.action,"id":open.id,"after":opened,"tab_request":tab}
    ]))
}

fn scenario(recording: Option<&Value>) -> Result<Value> {
    let files = inputs();
    let dir = tempfile::tempdir()?;
    let source = stage(dir.path())?;
    if let Some(record) = recording {
        if record["source"] != source {
            return Err("explain source changed".into());
        }
        if record["inputs"] != files {
            return Err("explain inputs changed".into());
        }
    }
    let steps = run(dir.path(), &files)?;
    let result = json!({"kind":"explorer-explain","version":1,"source":source,
        "inputs":files,"steps":steps});
    if recording.is_some_and(|record| record != &result) {
        return Err("explain recording diverged".into());
    }
    if serde_json::to_vec_pretty(&result)?.len() as u64 + 1 > MAX_RECORD {
        return Err("explain recording exceeds byte limit".into());
    }
    Ok(result)
}

pub(crate) fn record() -> Result<Value> {
    scenario(None)
}

pub(crate) fn replay(path: &Path) -> Result<Value> {
    let bytes = bounded(path, MAX_RECORD)?;
    let record = serde_json::from_slice(&bytes).map_err(|_| "invalid explain JSON")?;
    scenario(Some(&record))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{
            Result,
            explain::{MAX_RECORD, record, replay},
        },
        serde_json::json,
        std::fs,
    };

    #[test]
    fn explains_and_replays_only_the_approved_scenario() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("scenario.json");
        let recording = record()?;
        let bytes = serde_json::to_string_pretty(&recording)?;
        assert!(!bytes.contains(env!("CARGO_MANIFEST_DIR")));
        assert!(!bytes.contains("/Users/"));
        fs::write(&path, &bytes)?;
        assert_eq!(replay(&path)?, recording);
        let step = &recording["steps"][1];
        assert_eq!(step["id"], "/sample/src/main.rs");
        assert_eq!(step["before"]["observed"]["selected"], false);
        let after = &step["after"];
        assert_eq!(after["observed"]["selected"], true);
        assert!(after["observed"]["module_path"].is_null());
        assert!(after["observed"]["source_line"].is_number());
        assert_eq!(after["observed"]["last_event"]["kind"], "draw");
        assert_eq!(
            after["observed"]["draw_cause"],
            "message delivered to update"
        );
        assert_eq!(
            after["declared"]["classes"],
            json!(["tree-row", "tree-selected"])
        );
        assert_eq!(
            recording["steps"][2]["tab_request"]["props"]["path"],
            "readme.md"
        );

        for (pointer, expected) in [
            ("/source/mods~1explorer~1main.luau", "source changed"),
            ("/inputs/expanded/dirs/src/0/name", "inputs changed"),
            ("/steps/1/after/observed/selected", "diverged"),
            ("/steps/2/id", "diverged"),
        ] {
            let mut changed = recording.clone();
            *changed
                .pointer_mut(pointer)
                .ok_or("missing fixture field")? = json!("/private");
            fs::write(&path, serde_json::to_vec(&changed)?)?;
            let error = replay(&path).unwrap_err().to_string();
            assert!(error.contains(expected));
            assert!(!error.contains("private"));
        }
        Ok(())
    }

    #[test]
    fn rejects_oversize_before_parsing() -> Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        file.as_file().set_len(MAX_RECORD + 1)?;
        assert!(
            replay(file.path())
                .unwrap_err()
                .to_string()
                .contains("byte limit")
        );
        Ok(())
    }
}
