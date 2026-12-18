//! A small reproducible input race. Deliberately hold a real notification
//! across two more edits. Capture only the synthetic topic and observations.
use {
    crate::{Live, OWNER, Result, app, click, restore, reveal, tree},
    moonframe_core::{
        Acting, Action, Data, Input, ListWindow, SemanticAction, ViewAct, Workspace,
        perf::ProviderRevision,
    },
    moonframe_providers::{Event, Newest, Publish, to_json},
    serde_json::{Value, json},
    std::{
        fs,
        time::{Duration, Instant},
    },
};

const QUERIES: [&str; 3] = ["sample", "sample-1", "sample-127"];
const FILE: &str = "sample-127.txt";
const MAX_RECORD: usize = 64 * 1024;

// A change detector, not an authenticity check.
fn isolated() -> Result<(tempfile::TempDir, Workspace, String)> {
    let dir = tempfile::tempdir()?;
    fs::create_dir_all(dir.path().join("mods/explorer"))?;
    fs::create_dir_all(dir.path().join("components"))?;
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod { view = function() return ui.mount "explorer" end }"#,
    )?;
    let mut hash = 0xcbf29ce484222325_u64;
    for path in ["mods/explorer/main.luau", "components/file-icon.luau"] {
        let bytes = fs::read(app().join(path))?;
        fs::write(dir.path().join(path), &bytes)?;
        for byte in bytes {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    let ws = Workspace::open(dir.path(), false);
    Ok((dir, ws, format!("fnv1a64-{hash:016x}")))
}

fn wake(live: &Live) -> Result<Newest> {
    match live.events.recv_timeout(Duration::from_secs(5))? {
        Event::Newest { newest, .. } => Ok(newest),
        Event::Failed { problem, .. } => Err(problem.to_string().into()),
        _ => Err("expected a latest-only publication".into()),
    }
}

fn accept(live: &Live, pending: Option<Newest>, expected: u64) -> Result<(Data, ProviderRevision)> {
    let mut first = pending;
    // The old notification may now be empty, or carry the winning answer.
    for _ in 0..32 {
        let mailbox = match first.take() {
            Some(event) => event,
            None => wake(live)?,
        };
        if let Some((data, revision)) = mailbox.take_with_revision() {
            let revision = revision.ok_or("missing revision")?;
            if revision.request != expected {
                return Err(format!("expected revision {expected}, got {revision:?}").into());
            }
            return Ok((fixed(data)?, revision));
        }
    }
    Err("no current result after replacement".into())
}

fn fixed(data: Data) -> Result<Data> {
    let Data::Map(mut fields) = data else {
        return Err("missing file topic".into());
    };
    for (key, name) in [
        ("path", "/fixture"),
        ("cwd", "/fixture"),
        ("root", "fixture"),
    ] {
        fields.insert(key.to_owned(), Data::from(name));
    }
    Ok(Data::Map(fields))
}

fn fill(ws: &mut Workspace, query: &str) -> Result<Data> {
    let view = tree(ws)?;
    let field = view
        .nodes
        .iter()
        .find(|n| n.role == "textbox")
        .ok_or("missing filter")?;
    let Acting::Fill {
        owner,
        to,
        change: Some(change),
        text,
        ..
    } = ws.view_act(
        OWNER,
        &|n| n == OWNER,
        &field.reference,
        &ViewAct::Fill(query.into()),
    )?
    else {
        return Err("filter has no change action".into());
    };
    ws.dispatch(&owner, &Action::Send {
        to,
        msg: Input::message_at(&change, &text, text.len()),
    });
    let mut messages = ws.take_outbox().into_iter();
    let (provider, from, msg) = messages.next().ok_or("filter sent no request")?;
    if provider != "files"
        || from != OWNER
        || messages.next().is_some()
        || msg.get("query").and_then(Data::as_str) != Some(query)
    {
        return Err("unexpected effects from filter".into());
    }
    Ok(msg)
}

fn restored(record: &Value, key: &str, request: u64) -> Result<(Data, ProviderRevision)> {
    let generation = record["generations"][key]
        .as_u64()
        .ok_or("missing generation")?;
    if generation < request {
        return Err("generation predates request".into());
    }
    Ok((restore(&record[key])?, ProviderRevision {
        request,
        generation,
    }))
}

fn observe(ws: &Workspace) -> Result<Value> {
    let view = tree(ws)?;
    let slot = ws.slot(OWNER).ok_or("missing mod")?;
    let selected = view
        .nodes
        .iter()
        .filter(|n| n.selected)
        .filter_map(|n| n.semantic.as_ref().map(|a| &a.id))
        .collect::<Vec<_>>();
    Ok(json!({
        "applied":ws.host_revision("files").map(|r|r.request),
        "list":view.nodes.iter().find_map(|n|n.list.as_ref()).map(|l|to_json(&l.data())),
        "selected":selected,
        "why":slot.view_cause().map(ToString::to_string),
        "draw_revisions":slot.view_history().filter_map(|s|s.source_revision.map(|r|r.request)).collect::<Vec<_>>(),
    }))
}

struct Run {
    record: Value,
    elapsed: Duration,
}

enum Mode<'a> {
    Live(&'a mut Live),
    Replay(&'a Value),
}

fn run(mut mode: Mode<'_>) -> Result<Run> {
    let (_dir, mut ws, source) = isolated()?;
    if let Mode::Replay(record) = &mode
        && record["source"] != source
    {
        return Err("recorded Luau sources differ".into());
    }
    ws.trace_view(OWNER, true);
    let (initial, first) = match &mode {
        Mode::Live(live) => accept(live, None, 1)?,
        Mode::Replay(record) => restored(record, "initial", 1)?,
    };
    let start = to_json(&initial);
    ws.set_host_revision("files", initial, Some(first));
    reveal(&mut ws, 128)?;
    let target = SemanticAction {
        action: "explorer.select".into(),
        id: format!("/fixture/{FILE}"),
    }
    .reference(OWNER);
    if click(&mut ws, &target)?.is_some() {
        return Err("selection requested a provider".into());
    }
    let before = observe(&ws)?;
    let mut pending = None;
    let mut edits = Vec::new();
    let mut last = Instant::now();
    for (index, query) in QUERIES.iter().enumerate() {
        last = Instant::now();
        let request = fill(&mut ws, query)?;
        let observation = observe(&ws)?;
        if !observation["list"].is_null() {
            return Err("stale rows while filtering".into());
        }
        edits.push(json!({"request":to_json(&request),"during":observation}));
        if let Mode::Live(live) = &mut mode {
            live.provider.receive(&live.handle, OWNER, request);
            if index == 0 {
                pending = Some(wake(live)?);
            }
        }
    }
    // The renderer would reveal row 1 on a new query.
    ws.set_list_window(OWNER, "tree", ListWindow::FIRST);
    let (winner, final_revision) = match &mode {
        Mode::Live(live) => accept(live, pending, 4)?,
        Mode::Replay(record) => restored(record, "winner", 4)?,
    };
    if final_revision.generation.saturating_sub(first.generation) < 3 {
        return Err("missing worker revisions".into());
    }
    let snapshot = winner.clone();
    ws.set_host_revision("files", winner, Some(final_revision));
    let elapsed = last.elapsed();
    let after = observe(&ws)?;
    // A search cursor also highlights the first match. Verify the stored
    // selection independently so a reset during filtering cannot pass.
    let state = ws
        .slot(OWNER)
        .and_then(|slot| slot.state())
        .ok_or("missing Explorer state")??;
    if state.get("selected").and_then(Data::as_str) != Some(FILE)
        || state.get("selectedRoot").and_then(Data::as_str) != Some("/fixture")
    {
        return Err("filter displaced the logical selection".into());
    }
    let chosen = json!([format!("/fixture/{FILE}")]);
    if before["selected"] != chosen
        || after["selected"] != chosen
        || after["list"]["count"] != 1
        || after["draw_revisions"] != json!([1, 4])
    {
        return Err(format!("wrong winning selection or revisions: {before} -> {after}").into());
    }
    let record = json!({
        "version":2,"kind":"filter-race","source":source,
        "generations":{"initial":first.generation,"winner":final_revision.generation},
        "initial":start,"winner":to_json(&snapshot),
        "events":{"before":before,"edits":edits,"superseded":[2,3],"after":after}
    });
    if serde_json::to_vec_pretty(&record)?.len() >= MAX_RECORD {
        return Err("race recording exceeds byte budget".into());
    }
    Ok(Run { record, elapsed })
}

fn capture() -> Result<Run> {
    let data = tempfile::tempdir()?;
    for n in 0..128 {
        fs::write(data.path().join(format!("sample-{n:03}.txt")), "")?;
    }
    let mut live = Live::with_publish(data.path(), Publish::Latest)?;
    run(Mode::Live(&mut live))
}

pub(crate) fn record() -> Result<Value> {
    Ok(capture()?.record)
}

pub(crate) fn verify(record: &Value) -> Result<Value> {
    if record["version"] != 2
        || record["kind"] != "filter-race"
        || serde_json::to_vec_pretty(record)?.len() >= MAX_RECORD
    {
        return Err("incompatible race recording, source or size".into());
    }
    let observed = run(Mode::Replay(record))?.record;
    if &observed != record {
        return Err("filter requests, revisions or selection diverged".into());
    }
    Ok(observed["events"].clone())
}

pub(crate) fn benchmark() -> Result<()> {
    println!("sample,last_edit_to_apply_us,replay_us");
    for sample in 0..=30 {
        let run = capture()?;
        let start = Instant::now();
        verify(&run.record)?;
        println!(
            "{sample},{},{}",
            run.elapsed.as_micros(),
            start.elapsed().as_micros()
        );
    }
    Ok(())
}
