//! Inspect the real Explorer in a fresh workspace, or replay saved inputs.
//! Live capture uses the same native provider as both desktop hosts.
//! The editor can request a tab. No host effects are executed.
#[path = "explorer/explain.rs"]
mod explain;
#[path = "explorer/race.rs"]
mod race;
#[path = "explorer/view_bench.rs"]
mod view_bench;

use {
    moonframe_core::{
        Acting, AppLayer, Data, ListSource, ListWindow, Roots, SemanticAction, SharedList, ViewAct,
        ViewWork, Workspace,
    },
    moonframe_providers::{Event, Handle, Native, from_json, to_json},
    serde_json::{Value, json},
    std::{
        env, fs,
        path::{Path, PathBuf},
        sync::{Arc, mpsc},
        time::Duration,
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OWNER: &str = "explorer";
const VERSION: u32 = 1;

fn app() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app")
}

fn workspace() -> Result<(tempfile::TempDir, Workspace)> {
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod { view = function() return ui.mount "explorer" end }"#,
    )?;
    let roots = Roots::hosted(
        app(),
        AppLayer {
            path: dir.path().to_owned(),
            keep: vec![OWNER.into(), "editor".into()],
        },
        vec![],
        None,
    );
    let workspace = Workspace::open(roots, false);
    Ok((dir, workspace))
}

struct Live {
    provider: Box<dyn Native>,
    handle: Handle,
    events: mpsc::Receiver<Event>,
}

impl Live {
    fn start(root: &Path) -> Result<Self> {
        Self::with_publish(root, moonframe_providers::Publish::All)
    }

    fn with_publish(root: &Path, publish: moonframe_providers::Publish) -> Result<Self> {
        let (events, rx) = mpsc::channel();
        let handle = Handle::with_publish(
            "files",
            root,
            Data::Nil,
            Arc::new(move |event| {
                let _ = events.send(event);
            }),
            publish,
        );
        let mut provider = moonframe_docs::explorer::at(root);
        provider.start(&handle)?;
        Ok(Self {
            provider,
            handle,
            events: rx,
        })
    }

    fn next(&self) -> Result<Data> {
        match self.events.recv_timeout(Duration::from_secs(10))? {
            Event::Published { data, .. } if data.get("available") == Some(&Data::Bool(true)) => {
                Ok(data)
            },
            Event::Failed { problem, .. } => Err(problem.to_string().into()),
            _ => Err("folder unavailable".into()),
        }
    }

    fn request(&mut self, message: Data) -> Result<Data> {
        self.provider.receive(&self.handle, OWNER, message);
        self.next()
    }
}

// The recording is a local file, not one provider message. Keep ordinary
// metadata and each row under the host JSON limits, rebuilding virtual
// sequences so a replay never presents the Luau VM with a huge table.
#[derive(Debug)]
struct Recorded(Vec<Data>);
impl ListSource for Recorded {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn revision(&self) -> u64 {
        0
    }

    fn get(&self, index: usize) -> Option<Data> {
        self.0.get(index).cloned()
    }
}

fn restore_rows(entries: &Value) -> Result<Data> {
    let rows = entries
        .as_array()
        .ok_or("expected rows")?
        .iter()
        .map(from_json)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(SharedList::new(Arc::new(Recorded(rows))).into())
}

fn restore(input: &Value) -> Result<Data> {
    let mut fields = std::collections::BTreeMap::new();
    for (k, v) in input.as_object().ok_or("expected listing")? {
        if k == "filters" {
            let mut filters = std::collections::BTreeMap::new();
            for (owner, value) in v.as_object().ok_or("missing filters")? {
                let mut filter = value.as_object().ok_or("invalid filter")?.clone();
                let rows = filter.remove("rows").ok_or("missing matches")?;
                let Data::Map(mut metadata) = from_json(&Value::Object(filter))? else {
                    return Err("invalid filter".into());
                };
                metadata.insert("rows".to_owned(), restore_rows(&rows)?);
                filters.insert(owner.clone(), Data::Map(metadata));
            }
            fields.insert(k.clone(), Data::Map(filters));
            continue;
        }
        if k != "dirs" {
            fields.insert(k.clone(), from_json(v)?);
            continue;
        }
        let mut dirs = std::collections::BTreeMap::new();
        for (name, entries) in v.as_object().ok_or("missing directories")? {
            dirs.insert(name.clone(), restore_rows(entries)?);
        }
        fields.insert(k.clone(), Data::Map(dirs));
    }
    Ok(Data::Map(fields))
}

fn reveal(ws: &mut Workspace, row: usize) -> Result<()> {
    let count = ws.list(OWNER, "tree").map_or(0, |list| list.count);
    if !(1..=count).contains(&row) {
        return Err(format!("row {row} out of bounds for {count} rows").into());
    }
    ws.set_list_window(OWNER, "tree", ListWindow {
        start: row - 1,
        len: 64,
    });
    Ok(())
}

fn tree(ws: &Workspace) -> Result<moonframe_core::ViewTree> {
    if let Some((owner, error)) = ws.problems().first() {
        return Err(format!("{owner}: {error}").into());
    }
    Ok(ws.view_tree(OWNER, &|name| name == OWNER, &|_, _| None)?)
}

fn inspect(ws: &Workspace) -> Result<Value> {
    let view = tree(ws)?;
    let snapshot = ws.view_snapshot(OWNER).ok_or("missing Explorer")?;
    let actions = view
        .nodes
        .iter()
        .filter_map(|node| {
            let target = node.semantic.as_ref()?;
            Some(json!({
                "action": target.action,
                "id": target.id,
                "ref": node.reference,
                "label": node.name,
                "selected": node.selected,
                "disabled": node.disabled,
            }))
        })
        .collect::<Vec<_>>();
    let selection = snapshot
        .state
        .as_ref()
        .and_then(|s| s.get("selected"))
        .and_then(Data::as_str);
    Ok(json!({
        "version": VERSION,
        "tree": view.lines(),
        "truncated": view.truncated,
        "actions": actions,
        "reads": snapshot.reads,
        "draws": snapshot.draws,
        "why": snapshot.cause.map(|cause| cause.to_string()),
        "selection": selection,
        "tab_request": ws.topic("tabs/main/open").map(to_json),
    }))
}

fn click(ws: &mut Workspace, reference: &str) -> Result<Option<Data>> {
    let Acting::Send { owner, action } =
        ws.view_act(OWNER, &|name| name == OWNER, reference, &ViewAct::Click)?
    else {
        return Err("expected a named click".into());
    };
    ws.dispatch(&owner, &action);
    Ok(ws
        .take_outbox()
        .into_iter()
        .find_map(|(provider, _, msg)| (provider == "files").then_some(msg)))
}

fn capture(root: &Path, args: &[String], mode: &str) -> Result<Value> {
    let record = mode == "isolate";
    let root = root.canonicalize()?;
    let (actions, rest) = args.as_chunks::<2>();
    if !root.is_dir() || !rest.is_empty() {
        return Err("expected DIRECTORY followed by ACTION TARGET pairs".into());
    }
    let (_dir, mut ws) = workspace()?;
    ws.trace_view(OWNER, mode == "profile");
    let mut live = Live::start(&root)?;
    let first = live.next()?;
    let mut steps = Vec::new();
    let mut start = json!({});
    if record {
        start["files"] = to_json(&first);
    }
    ws.set_host("files", first);
    if record {
        start["view"] = inspect(&ws)?;
        steps.push(start);
    }
    for [verb, path] in actions {
        if verb == "reveal" {
            let row = path.parse::<usize>()?;
            reveal(&mut ws, row)?;
            if record {
                steps.push(json!({"reveal":row,"view":inspect(&ws)?}));
            }
            continue;
        }
        let action = format!("explorer.{verb}");
        let id = if path == "." {
            root.clone()
        } else {
            root.join(path)
        };
        let id = id.to_str().ok_or("expected a UTF-8 path")?;
        let reference = SemanticAction {
            action,
            id: id.to_owned(),
        }
        .reference(OWNER);
        let mut step = json!({"click": reference});
        if let Some(request) = click(&mut ws, &reference)? {
            if record {
                step["request"] = to_json(&request);
            }
            let data = live.request(request)?;
            if record {
                step["files"] = to_json(&data);
            }
            ws.set_host("files", data);
        }
        if record {
            step["view"] = inspect(&ws)?;
            steps.push(step);
        }
    }
    if mode == "profile" {
        let view = inspect(&ws)?;
        let slot = ws.slot(OWNER).ok_or("missing Explorer")?;
        let samples = slot
            .view_history()
            .map(|sample| {
                let (kind, cause) = match &sample.work {
                    ViewWork::Update => ("update", None),
                    ViewWork::Draw(why) => ("draw", Some(why.to_string())),
                };
                json!({
                    "work":kind, "cause":cause,
                    "us":sample.elapsed.as_micros(), "ok":sample.succeeded
                })
            })
            .collect::<Vec<_>>();
        return Ok(json!({"version":VERSION,"samples":samples,"view":view}));
    }
    if !record {
        return inspect(&ws);
    }
    Ok(json!({"version":VERSION,"steps":steps}))
}

fn replay(record: &Value) -> Result<Value> {
    if record["kind"] == "filter-race" {
        return Ok(race::verify(record)?["after"].clone());
    }
    if record["version"] != VERSION {
        return Err("unknown recording version".into());
    }
    let (_dir, mut ws) = workspace()?;
    let steps = record["steps"].as_array().ok_or("missing steps")?;
    for (index, step) in steps.iter().enumerate() {
        if let Some(row) = step.get("reveal") {
            reveal(&mut ws, serde_json::from_value(row.clone())?)?;
        } else if index != 0 {
            let reference = step["click"].as_str().ok_or("missing click")?;
            let listing = click(&mut ws, reference)?;
            let request = listing.as_ref().map(to_json);
            let same = if let Some(paths) = step.get("open") {
                // Early v1 recordings saved only the folder set.
                request.as_ref().and_then(|msg| msg.get("open")) == Some(paths)
            } else {
                request.as_ref() == step.get("request")
            };
            if !same || listing.is_some() != step.get("files").is_some() {
                return Err(format!("provider request changed at step {index}").into());
            }
        }
        if let Some(input) = step.get("files") {
            ws.set_host("files", restore(input)?);
        }
        if inspect(&ws)? != step["view"] {
            return Err(format!("Explorer diverged at step {index}").into());
        }
    }
    Ok(steps.last().ok_or("empty recording")?["view"].clone())
}

/// Summarize observed changes only after replay verified every transition.
fn trace(record: &Value) -> Result<Value> {
    if record["kind"] == "filter-race" {
        return race::verify(record);
    }
    replay(record)?;
    let steps = record["steps"].as_array().ok_or("missing steps")?;
    let mut events = Vec::new();
    for pair in steps.windows(2) {
        let before = &pair[0]["view"];
        let step = &pair[1];
        let after = &step["view"];
        if let Some(row) = step.get("reveal") {
            events.push(json!({"reveal":row,"last_view_cause":after["why"]}));
            continue;
        }
        let control = before["actions"]
            .as_array()
            .and_then(|actions| actions.iter().find(|item| item["ref"] == step["click"]))
            .ok_or("click was not in the recorded tree")?;
        let mut event = json!({
            "action": control["action"],
            "id": control["id"],
            "last_view_cause": after["why"],
        });
        if let Some(open) = step["request"].get("open").or_else(|| step.get("open")) {
            event["requested_folders"] = open.clone();
        }
        for field in ["selection", "tab_request"] {
            if before[field] != after[field] {
                event[field] = json!({"from": before[field], "to": after[field]});
            }
        }
        events.push(event);
    }
    Ok(json!({"version": VERSION, "events": events}))
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let answer = match args.as_slice() {
        [mode] if mode == "explain" => explain::record()?,
        [mode, file] if mode == "explain-replay" => explain::replay(Path::new(file))?,
        [mode] if mode == "race" => race::record()?,
        [mode] if mode == "race-bench" => return race::benchmark(),
        [mode] if mode == "view-bench" => return view_bench::benchmark(std::io::stdout().lock()),
        [mode, file] if mode == "trace" => trace(&serde_json::from_slice(&fs::read(file)?)?)?,
        [mode, file] if mode == "replay" => replay(&serde_json::from_slice(&fs::read(file)?)?)?,
        [mode, folder, rest @ ..] if matches!(mode.as_str(), "inspect" | "isolate" | "profile") => {
            capture(Path::new(folder), rest, mode)?
        },
        [] => json!({"version":VERSION,"commands":{
            "explain":"Explain selection and open in a fixed synthetic sidebar, with source fingerprints",
            "explain-replay":"RECORDING.json → verify a bounded explain recording offline",
            "race":"Record three competing filters on a disposable synthetic fixture, format v2",
            "race-bench":"CSV, one warmup and 30 filter races with checked replay",
            "view-bench":"CSV, one warmup and 30 alternating Explorer selections, dispatch and nested update and full view in ns",
            "inspect":"DIRECTORY [ACTION RELATIVE_PATH]... → drawn controls, selection and cause",
            "profile":"same arguments → last 128 update and draw attempts in microseconds, excludes I/O and display",
            "isolate":"same arguments → recording with file names and absolute paths, keep private",
            "trace":"RECORDING.json → replay and show clicks, provider requests and observed changes",
            "replay":"RECORDING.json → verify each step offline against this checkout"},
            "actions":"Use reveal N to materialize rows starting at N (one-based). Pass the suffix of a listed explorer.* click and its relative path, or . for the root."}),
        _ => return Err("run without arguments for help".into()),
    };
    println!("{}", serde_json::to_string_pretty(&answer)?);
    Ok(())
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{Data, Live, OWNER, capture, replay, to_json, trace},
        std::fs,
    };

    #[test]
    fn replays_racing_filters_after_the_fixture_is_gone() -> crate::Result<()> {
        let recording = crate::race::record()?;
        let bytes = serde_json::to_vec_pretty(&recording)?;
        let mut input: serde_json::Value = serde_json::from_slice(&bytes)?;
        assert_eq!(input["initial"]["path"], "/fixture");
        assert_eq!(input["winner"]["cwd"], "/fixture");
        assert_eq!(replay(&input)?["applied"], 4);
        assert_eq!(trace(&input)?["superseded"], serde_json::json!([2, 3]));
        input["events"]["edits"][1]["request"]["query"] = "wrong".into();
        assert!(replay(&input).is_err());
        let mut input = recording.clone();
        input["winner"]["filters"][""]["query"] = "sample".into();
        assert!(replay(&input).is_err());
        let mut input = recording.clone();
        input["events"]["after"]["applied"] = 3.into();
        assert!(trace(&input).is_err());
        let mut input = recording.clone();
        input["source"] = "wrong".into();
        assert!(replay(&input).is_err());
        let mut input = recording;
        input["extra"] = "x".repeat(65536).into();
        assert!(replay(&input).is_err());
        Ok(())
    }

    #[test]
    fn reveals_and_replays_the_last_of_ten_thousand_files() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        for i in 1..=10_000 {
            fs::write(dir.path().join(format!("sample-{i:05}.txt")), "")?;
        }
        let recording = capture(
            dir.path(),
            &[
                "reveal".into(),
                "10000".into(),
                "select".into(),
                "sample-10000.txt".into(),
            ],
            "isolate",
        )?;
        dir.close()?;
        let result = replay(&recording)?;
        assert_eq!(result["selection"], "sample-10000.txt");
        assert_eq!(trace(&recording)?["events"][0]["reveal"], 10000);
        Ok(())
    }

    #[test]
    fn a_recording_survives_removing_the_original_directory()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("design"))?;
        fs::write(root.join("design/two words.md"), "private body")?;
        fs::write(root.join("two words.md"), "another body")?;
        let mut recording = capture(
            root,
            &[
                "expand".into(),
                "design".into(),
                "open".into(),
                "design/two words.md".into(),
            ],
            "isolate",
        )?;
        assert!(!recording.to_string().contains("private body"));
        assert!(
            recording["steps"][1]["files"]["dirs"]["design"][0]
                .get("size")
                .is_none()
        );
        dir.close()?;
        let view = replay(&recording)?;
        assert_eq!(view["selection"], "design/two words.md");
        assert_eq!(view["tab_request"]["title"], "two words.md");
        let history = trace(&recording)?;
        let events = &history["events"];
        assert_eq!(events[0]["requested_folders"], "design");
        assert!(events[0].get("tab_request").is_none());
        assert_eq!(events[1]["selection"]["to"], "design/two words.md");
        assert_eq!(
            events[1]["tab_request"]["to"]["props"]["path"],
            "design/two words.md"
        );
        recording["steps"][1]["request"]["open"] = "different".into();
        assert!(replay(&recording).is_err());
        recording["steps"][1]["request"]["open"] = "design".into();
        recording["steps"][1]["request"]["sizes"] = true.into();
        assert!(replay(&recording).is_err());
        recording["steps"][1]["request"]["sizes"] = false.into();
        recording["steps"][1]["view"]["tree"] = "divergence".into();
        assert!(replay(&recording).is_err());
        Ok(())
    }

    #[test]
    fn refreshes_ignore_rules_outside_watched_directories() -> crate::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("checkout");
        let git = root.join(".git");
        for folder in ["info", "objects", "refs/heads"] {
            fs::create_dir_all(git.join(folder))?;
        }
        fs::write(git.join("HEAD"), "ref: refs/heads/main\n")?;
        let global = dir.path().join("global-ignore");
        fs::write(
            git.join("config"),
            format!("[core]\nexcludesFile = \"{}\"\n", global.display()),
        )?;
        fs::write(root.join("rule-target.txt"), "")?;
        let mut live = Live::start(&root)?;
        let ignored = |data: &Data| to_json(data)["dirs"][""][0]["ignored"].clone();
        assert_eq!(ignored(&live.next()?), false);
        for rules in [global, git.join("info/exclude")] {
            fs::write(&rules, "rule-target.txt\n")?;
            live.provider.tick(&live.handle);
            assert_eq!(ignored(&live.next()?), true);
            fs::remove_file(rules)?;
            live.provider.tick(&live.handle);
            assert_eq!(ignored(&live.next()?), false);
        }
        Ok(())
    }

    #[test]
    fn searches_each_owners_visible_rows_and_tracks_real_renames() -> crate::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("src"))?;
        fs::write(root.join("src/Öland.txt"), "abcdef")?;
        fs::write(root.join("Öland.txt"), "123")?;
        let mut live = Live::start(root)?;
        let first = live.next()?;
        let listing = to_json(&first);
        assert_eq!(listing["dirs"][""][0]["name"], "src");
        assert!(listing["dirs"][""][1].get("size").is_none());
        let search = |owner: &str, open: &str| {
            Data::map([
                ("owner", Data::from(owner)),
                ("query", Data::from("öLAN")),
                ("open", Data::from(open)),
                ("sizes", Data::Bool(true)),
            ])
        };
        live.provider
            .receive(&live.handle, OWNER, search("tab", "src"));
        let expanded = live.next()?;
        let listing = to_json(&expanded);
        assert_eq!(listing["expanded"][""][0], 1);
        let rows = &listing["filters"]["tab"]["rows"];
        assert_eq!(rows[0]["parent"], "src");
        assert_eq!(rows[0]["size"], 6);
        assert_eq!(rows[1]["parent"], "");
        live.provider
            .receive(&live.handle, OWNER, search("sidebar", ""));
        let both = live.next()?;
        assert_eq!(
            expanded.get("filters").unwrap().get("tab"),
            both.get("filters").unwrap().get("tab")
        );
        let listing = to_json(&both);
        let rows = listing["filters"]["sidebar"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["size"], 3);
        fs::rename(root.join("src/Öland.txt"), root.join("src/changed.txt"))?;
        let changed = to_json(&live.next()?);
        assert_eq!(changed["dirs"]["src"][0]["name"], "changed.txt");
        assert_eq!(
            changed["filters"]["tab"]["rows"],
            listing["filters"]["sidebar"]["rows"]
        );
        Ok(())
    }

    #[test]
    fn rejects_escape_and_git_and_bounds_reveal() -> crate::Result<()> {
        let dir = tempfile::tempdir()?;
        let outside = tempfile::tempdir()?;
        fs::create_dir(dir.path().join(".git"))?;
        std::os::unix::fs::symlink(outside.path(), dir.path().join("escape"))?;
        let mut live = Live::start(dir.path())?;
        live.next()?;
        let answer = to_json(&live.request(Data::map([("open", Data::from("escape\n.git\n.."))]))?);
        assert_eq!(answer["dirs"].as_object().unwrap().len(), 1);
        assert_eq!(answer["dirs"][""].as_array().unwrap().len(), 1);
        assert!(capture(dir.path(), &["reveal".into(), "2".into()], "inspect").is_err());
        Ok(())
    }
}
