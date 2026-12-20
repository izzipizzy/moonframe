//! The parent owns the disposable project. The peer has exited before
//! any write. A worker receipt and the subsequent draw are separate facts.
use {
    crate::{HINT, Result},
    moonframe_core::{DEVTOOLS, Node, Weight, Workspace},
    moonframe_providers::{
        source_files::{CommitError, commit_reviewed},
        window_agent::proposal::ApprovedPatch,
    },
    notify::{Event, EventKind, RecursiveMode, Watcher},
    std::{
        fs,
        io::Write,
        path::Path,
        sync::mpsc,
        time::{Duration, Instant},
    },
    tempfile::{NamedTempFile, TempDir},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scenario {
    Approved,
    Conflict,
    Replaced,
}

fn hint(node: &Node) -> Option<Weight> {
    match node {
        Node::Text(text) if text.text == HINT => text.weight,
        Node::Stack(stack) => stack.children.iter().find_map(hint),
        Node::List(list) => list.rows.iter().find_map(hint),
        _ => None,
    }
}

fn replace(path: &Path, source: &str) -> Result<()> {
    let mut staged = NamedTempFile::new_in(path.parent().ok_or("missing module directory")?)?;
    staged.write_all(source.as_bytes())?;
    staged.persist(path)?;
    Ok(())
}

pub(crate) fn run(
    scenario: Scenario,
    project: TempDir,
    path: &Path,
    patch: ApprovedPatch,
    ws: &mut Workspace,
) -> Result<()> {
    let root = project.path().canonicalize()?;
    let original = fs::read_to_string(path)?;
    let candidate = patch.apply_to(&original)?;
    let approved_hint = format!(r#""{HINT}", weight = "semibold""#);
    let other_hint = format!(r#""{HINT}", weight = "bold""#);
    let alternative = candidate.replacen(&approved_hint, &other_hint, 1);
    if alternative == candidate {
        return Err("the trial requires the semibold hint edit".into());
    }
    let (signal, events) = mpsc::sync_channel(1);
    let target = path.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Ok(event) = event
            && matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            )
            && event.paths.contains(&target)
        {
            let _ = signal.try_send(Instant::now());
        }
    })?;
    watcher.watch(
        path.parent().ok_or("missing module directory")?,
        RecursiveMode::NonRecursive,
    )?;
    let start = Instant::now();
    if scenario == Scenario::Conflict {
        replace(path, &alternative)?;
    }
    let done = commit_reviewed(root, DEVTOOLS, patch, || {})?;
    let receipt = done.recv_timeout(Duration::from_secs(10));
    if matches!(receipt, Err(_) | Ok(Err(CommitError::Recovery))) {
        return Err(format!(
            "unresolved write {receipt:?}, project retained at {}",
            project.keep().display()
        )
        .into());
    }
    let outcome = receipt?;
    let accepted = Instant::now();
    if scenario == Scenario::Conflict {
        if outcome != Err(CommitError::Conflict) {
            return Err(format!("expected a conflict, got {outcome:?}").into());
        }
    } else {
        outcome?;
        if fs::read_to_string(path)? != candidate {
            return Err("published bytes differ from approval".into());
        }
        if scenario == Scenario::Replaced {
            replace(path, &alternative)?;
        }
    }

    // A notification can predate the receipt or cover several changes.
    // Verify both the actual file and the first tree after this reload.
    let changed = events.recv_timeout(Duration::from_secs(10))?;
    let began = Instant::now();
    ws.reload();
    let returned = Instant::now();
    let (expected, weight) = if scenario == Scenario::Approved {
        (candidate, Weight::Semibold)
    } else {
        (alternative, Weight::Bold)
    };
    let slot = ws.slot(DEVTOOLS).ok_or("editor missing")?;
    if slot.source() != Some(path)
        || slot.error().is_some()
        || fs::read_to_string(path)? != expected
        || slot.view().and_then(hint) != Some(weight)
    {
        return Err("the reloaded editor did not show the expected source".into());
    }
    let us = |time: Instant| time.duration_since(start).as_micros();
    println!(
        "trial_us,{outcome:?},{weight:?},{},{},{},{}",
        us(accepted),
        us(changed),
        us(began),
        us(returned)
    );
    Ok(())
}
