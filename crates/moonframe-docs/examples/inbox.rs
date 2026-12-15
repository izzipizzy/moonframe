//! Replay two independent Luau inboxes with real latest-only mailboxes.
// keep-sorted start
#[path = "inbox/feed.rs"]
mod feed;
#[path = "inbox/pane.rs"]
mod pane;
#[path = "inbox/sources.rs"]
mod sources;
#[path = "inbox/stages.rs"]
mod stages;
// keep-sorted end

use {
    crate::{feed::Feed, pane::Pane, sources::Sources, stages::Stages},
    moonframe_core::{ListWindow, ViewAct, Workspace},
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{
        env,
        fs::File,
        io::Read,
        path::Path,
        time::{Duration, Instant},
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OWNERS: [&str; 2] = ["left", "right"];
const LIMIT: usize = 32 * 1024;
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/components");

fn inputs() -> Value {
    json!({"first":[50000,50002],"prepend":[3,2,1]})
}

fn number(value: &Value, max: usize) -> Result<usize> {
    value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (1..=max).contains(n))
        .ok_or_else(|| "invalid fixture input".into())
}

fn pending(ws: &Workspace) -> Result<Vec<&str>> {
    let targets = ws.outbox_targets().collect::<Vec<_>>();
    if targets != OWNERS {
        return Err(format!("wrong pending destinations {targets:?}").into());
    }
    Ok(targets)
}

fn drain(ws: &mut Workspace, ids: [&str; 2]) -> Result<Value> {
    let effects = ws.take_outbox().into_iter().map(|(target, sender, msg)| {
        json!({"target":target,"sender":sender,"message":to_json(&msg)})
    }).collect::<Vec<_>>();
    for ((owner, id), effect) in OWNERS.into_iter().zip(ids).zip(&effects) {
        if effect != &json!({"target":owner,"sender":owner,"message":{"open":id}}) {
            return Err(format!("unexpected effect {effect}").into());
        }
    }
    if effects.len() != OWNERS.len() {
        return Err("lost or duplicated pending effects".into());
    }
    Ok(Value::Array(effects))
}

struct Run {
    record: Value,
    apply: Duration,
}

fn run(
    root: &Path,
    input: &Value,
    manifest: Option<&Value>,
    full: bool,
    stages: &mut Stages,
) -> Result<Run> {
    let first = |index: usize| number(&input["first"][index], feed::COUNT - 128);
    let prepend = |index: usize| number(&input["prepend"][index], 32);
    let (a, b) = (first(0)?, first(1)?);
    let (old, right, left) = (prepend(0)?, prepend(1)?, prepend(2)?);
    let recipe = json!({"first":[a,b],"prepend":[old,right,left]});
    if &recipe != input || old == left || a == b {
        return Err("unexpected inbox recipe".into());
    }
    stages.mark("validate_ns")?;
    let sources = Sources::prepare(root, manifest, full)?;
    stages.mark("prepare_ns")?;
    let mut ws = sources.open();
    stages.mark("open_ns")?;
    if !ws.problems().is_empty() {
        return Err(format!("inbox load: {:?}", ws.problems()).into());
    }
    let [left_owner, right_owner] = OWNERS;
    let one = Feed::start(left_owner, stages.enabled())?;
    let two = Feed::start(right_owner, stages.enabled())?;
    let mut lhs = Pane::start(&mut ws, left_owner, one.wake(1, stages)?, a, 11.0)?;
    let before_left = lhs.observe(&ws, 0, 1)?;
    let mut rhs = Pane::start(&mut ws, right_owner, two.wake(1, stages)?, b, 23.0)?;
    let before_right = rhs.observe(&ws, 0, 1)?;
    if lhs.observe(&ws, 0, 1)? != before_left
        || ws
            .view_act(
                right_owner,
                &|_| true,
                before_left["selected"][0].as_str().ok_or("no selection")?,
                &ViewAct::Click,
            )
            .is_ok()
    {
        return Err("second inbox affected the first or accepted its reference".into());
    }
    let before = json!({"left": before_left, "right": before_right, "pending": pending(&ws)?});
    let (left_start, right_start) = (one.reads(), two.reads());

    stages.mark("initial_ns")?;
    one.request(old);
    let stale = one.wake(2, stages)?;
    stages.mark("stale_check_ns")?;
    two.request(right);
    let current = two.wake(2, stages)?;
    stages.mark("right_check_ns")?;
    one.request(left);
    stages.mark("left_request_ns")?;
    if stale.take_with_revision().is_some() {
        return Err("stale left result accepted".into());
    }
    stages.mark("reject_ns")?;
    let right_time = rhs.apply(&mut ws, current, 2, stages)?;
    if lhs.observe(&ws, 0, 1)? != before_left || one.reads() != left_start {
        return Err("right displaced left".into());
    }
    let right_after = rhs.observe(&ws, right, 2)?;
    let right_reads = two.reads() - right_start;
    let during = json!({
        "rejected": {"left": 2},
        "left": before_left, "right": right_after, "pending": pending(&ws)?
    });
    stages.mark("during_ns")?;
    let replacement = one.wake(3, stages)?;
    let left_time = lhs.apply(&mut ws, replacement, 3, stages)?;
    if rhs.observe(&ws, right, 2)? != right_after || two.reads() != right_start + right_reads {
        return Err("left displaced right".into());
    }
    let after = json!({
        "left": lhs.observe(&ws, left, 3)?, "right": right_after, "pending": pending(&ws)?
    });
    let left_reads = one.reads() - left_start;
    if left_reads != ListWindow::FIRST.len + left || right_reads != ListWindow::FIRST.len + right {
        return Err(
            format!("unexpected winner reads: left {left_reads}, right {right_reads}").into(),
        );
    }
    stages.reads(left_reads, right_reads);
    let effects = drain(&mut ws, [&lhs.selected, &rhs.selected])?;
    // Activate each saved cursor against the new rows, without opening anything.
    lhs.activate_focus(&mut ws)?;
    rhs.activate_focus(&mut ws)?;
    let activated = drain(&mut ws, [&lhs.focus, &rhs.focus])?;
    let record = json!({
        "version": 1, "kind": "two-inbox", "input": recipe, "sources": sources.manifest(&ws)?,
        "winner_reads": {"left": left_reads, "right": right_reads},
        "before": before, "during": during, "after": after,
        "effects": effects, "activated": activated
    });
    if serde_json::to_vec_pretty(&record)?.len() >= LIMIT {
        return Err("fixture too large".into());
    }
    Ok(Run {
        record,
        apply: right_time + left_time,
    })
}

fn capture() -> Result<Value> {
    Ok(run(
        Path::new(ROOT),
        &inputs(),
        None,
        true,
        &mut Stages::default(),
    )?
    .record)
}

fn replay(record: &Value, full: bool) -> Result<Duration> {
    measured(record, full, &mut Stages::default())
}

fn measured(record: &Value, full: bool, stages: &mut Stages) -> Result<Duration> {
    if record["version"] != 1
        || record["kind"] != "two-inbox"
        || serde_json::to_vec_pretty(record)?.len() >= LIMIT
    {
        return Err("incompatible inbox fixture".into());
    }
    let run = run(
        Path::new(ROOT),
        &record["input"],
        Some(&record["sources"]),
        full,
        stages,
    )?;
    if &run.record != record {
        return Err("inbox observations or sources diverged".into());
    }
    Ok(run.apply)
}

fn read(reader: impl Read) -> Result<Value> {
    let mut bytes = Vec::new();
    reader.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err("fixture exceeds byte budget".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [cmd] if cmd == "capture" => println!("{}", serde_json::to_string_pretty(&capture()?)?),
        [cmd, file] if cmd == "replay" => {
            let record = read(File::open(file)?)?;
            replay(&record, false)?;
            println!("{}", serde_json::to_string_pretty(&record["after"])?);
        },
        // One checked observation so controls can alternate binaries per pair.
        [cmd, file, mode] if cmd == "sample" && matches!(mode.as_str(), "full" | "isolated") => {
            let record = read(File::open(file)?)?;
            let stages = Stages::sample(&record, mode == "full")?;
            println!("{}", stages.header());
            println!("{}", stages.values());
        },
        [cmd, file] if cmd == "bench" || cmd == "stages" => {
            let record = read(File::open(file)?)?;
            if cmd == "bench" {
                println!("batch,mode,sample,apply_pair_us,replay_us");
            }
            for (batch, full) in [true, false, false, true].into_iter().enumerate() {
                let mode = if full {
                    "full"
                } else {
                    "isolated"
                };
                for sample in 0..=30 {
                    if cmd == "stages" {
                        let stages = Stages::sample(&record, full)?;
                        if batch == 0 && sample == 0 {
                            println!("batch,mode,sample,{}", stages.header());
                        }
                        println!("{batch},{mode},{sample},{}", stages.values());
                        continue;
                    }
                    let start = Instant::now();
                    let apply = replay(&record, full)?;
                    println!(
                        "{batch},{mode},{sample},{},{}",
                        apply.as_micros(),
                        start.elapsed().as_micros()
                    );
                }
            }
        },
        _ => return Err("usage: inbox capture | replay FILE | bench FILE | stages FILE | sample FILE full|isolated".into()),
    }
    Ok(())
}

#[cfg(test)]
#[path = "inbox/tests.rs"]
mod tests;
