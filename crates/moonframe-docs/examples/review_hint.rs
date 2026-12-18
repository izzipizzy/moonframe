//! Headless, two-process demonstration of a host review. The child owns
//! the private protocol pipes. Only the parent reads the developer's answer.
// keep-sorted start
#[path = "review_hint/peer.rs"]
mod peer;
#[path = "review_hint/trial.rs"]
mod trial;
// keep-sorted end

use {
    moonframe_core::{
        ActionPermission, AppLayer, CaptureGrant, DEVTOOLS, Data, Devtools, Request, Roots,
        SemanticAction, Workspace, with_fields,
    },
    moonframe_providers::window_agent::{
        WindowAgent,
        proposal::{ApprovedPatch, HintReview},
    },
    std::{
        fs,
        io::{self, BufReader, Write},
        path::Path,
        process::{Command, Stdio},
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SOURCE: &str = "app/mods/devtools/main.luau";
const HINT: &str = "saves, and the window reloads";

enum Destination<'a> {
    Patch(&'a Path),
    Trial(trial::Scenario),
}

fn editor(project: &Path, app: &Path) -> Result<Workspace> {
    let shell = project.join("main.luau");
    fs::write(
        &shell,
        "return mod {view=function() return ui.text 'sample' end}",
    )?;
    let path = shell.to_str().ok_or("expected UTF-8 project path")?;
    let roots = Roots::bundled(app.to_owned(), vec![], AppLayer {
        path: project.into(),
        keep: vec![DEVTOOLS.into()],
    });
    let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        Data::map([("select_tab", "source".into())]),
    );
    ws.app_topic(
        "selection",
        DEVTOOLS,
        Data::map([
            ("mod", "shell".into()),
            ("file", path.into()),
            ("element", "sample".into()),
        ]),
    );
    let reply = ws
        .take_requests()
        .into_iter()
        .find_map(|(owner, request)| match request {
            Request::Devtools(Devtools::Read { path: file, reply })
                if owner == DEVTOOLS && file == path =>
            {
                Some(reply)
            },
            _ => None,
        })
        .ok_or("the editor did not request the sample")?;
    let text = fs::read_to_string(shell)?;
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        with_fields(&reply, [("text".into(), text.into())].into()),
    );
    Ok(ws)
}

// Render the entire allowed change with up to three lines of context.
// A broader edit needs a different review surface.
fn diff(before: &str, after: &str) -> Result<String> {
    let old = before.split_inclusive('\n').collect::<Vec<_>>();
    let new = after.split_inclusive('\n').collect::<Vec<_>>();
    let mut changes = old
        .iter()
        .zip(&new)
        .enumerate()
        .filter(|(_, (a, b))| a != b);
    let (line, (removed, added)) = changes.next().ok_or("no change")?;
    if old.len() != new.len()
        || changes.next().is_some()
        || !before.ends_with('\n')
        || !after.ends_with('\n')
    {
        return Err("expected a single changed line".into());
    }
    let first = line.saturating_sub(3);
    let end = (line + 4).min(old.len());
    let range = format!("{},{}", first + 1, end - first);
    let mut patch = format!("--- a/{SOURCE}\n+++ b/{SOURCE}\n@@ -{range} +{range} @@\n");
    for (index, text) in old.iter().enumerate().take(end).skip(first) {
        if index == line {
            patch.push_str(&format!("-{removed}+{added}"));
        } else {
            patch.push_str(&format!(" {text}"));
        }
    }
    Ok(patch)
}

fn review(
    proposal: HintReview,
    source: &Path,
    destination: &Destination<'_>,
    agent: &mut WindowAgent,
    ws: &mut Workspace,
) -> Result<Option<ApprovedPatch>> {
    let patch = diff(proposal.before(), proposal.after())?;
    let action = match destination {
        Destination::Patch(_) => "keep this patch",
        Destination::Trial(_) => "test this write in a disposable project",
    };
    eprintln!("{patch}\nType approve to {action}. Any other answer discards it.");
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if answer.trim() != "approve" {
        proposal.reject();
        eprintln!("Discarded.");
        return Ok(None);
    }
    let result = proposal.approve(&fs::read_to_string(source)?);
    agent.drain_live(ws);
    let approved = result.try_recv()??;
    let latest = fs::read_to_string(source)?;
    if diff(&latest, &approved.apply_to(&latest)?)? != patch {
        return Err("review mismatch".into());
    }
    let Destination::Patch(output) = destination else {
        return Ok(Some(approved));
    };
    // Never overwrite an existing destination.
    let mut staged = tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
    staged.write_all(patch.as_bytes())?;
    staged.persist_noclobber(output)?;
    eprintln!("Kept the patch at {}", output.display());
    Ok(None)
}

fn host(destination: Destination<'_>) -> Result<()> {
    let project = tempfile::tempdir()?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = project.path().canonicalize()?;
    let source = match destination {
        Destination::Patch(_) => repo.join(SOURCE),
        Destination::Trial(_) => {
            let dir = root.join("mods").join(DEVTOOLS);
            fs::create_dir_all(&dir)?;
            let copy = dir.join("main.luau");
            fs::copy(repo.join(SOURCE), &copy)?;
            copy
        },
    };
    let mut ws = editor(&root, &repo.join("app"))?;
    if ws.slot(DEVTOOLS).and_then(|s| s.source()) != Some(source.as_path()) {
        return Err("unexpected editor source".into());
    }
    let (agent, client) = WindowAgent::new(CaptureGrant {
        owner: DEVTOOLS,
        inputs: &[],
    });
    let (mut agent, reviews) = agent
        .with_actions(ActionPermission::Read)
        .with_inspection()
        .with_hint_proposals(fs::read_to_string(&source)?, HINT, SemanticAction {
            action: "devtools.save".into(),
            id: "source".into(),
        });
    enum Event {
        Wake,
        End(io::Result<()>),
    }
    let (events, inbox) = mpsc::channel();
    let wake = events.clone();
    agent.install(
        &mut ws,
        Arc::new(move || {
            let _ = wake.send(Event::Wake);
        }),
    );
    ws.finish_capture_pick(|_| Some(DEVTOOLS.into()));

    let mut child = Command::new(std::env::current_exe()?)
        .arg("--peer")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let input = child.stdout.take().ok_or("missing request pipe")?;
    let output_pipe = child.stdin.take().ok_or("missing reply pipe")?;
    let worker = thread::spawn(move || {
        let result = client.serve(BufReader::new(input), output_pipe);
        let _ = events.send(Event::End(result));
    });
    let mut run = || -> Result<Option<ApprovedPatch>> {
        let mut reviewed = false;
        let mut retained = None;
        loop {
            match inbox.recv_timeout(Duration::from_secs(10))? {
                Event::Wake => {
                    agent.drain_live(&mut ws);
                    if let Ok(proposal) = reviews.try_recv() {
                        retained = review(proposal, &source, &destination, &mut agent, &mut ws)?;
                        reviewed = true;
                    }
                },
                Event::End(result) => {
                    result?;
                    return reviewed
                        .then_some(retained)
                        .ok_or_else(|| "no review offered".into());
                },
            }
        }
    };
    let result = run();
    drop(agent);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    worker.join().map_err(|_| "protocol worker failed")?;
    let approved = result?;
    if !status.success() {
        return Err("peer failed".into());
    }
    if let (Destination::Trial(scenario), Some(patch)) = (destination, approved) {
        trial::run(scenario, project, &source, patch, &mut ws)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let Some(arg) = args.next().filter(|_| args.next().is_none()) else {
        return Err("expected an output .patch filename or --trial".into());
    };
    if arg == "--peer" {
        return peer::run();
    }
    let destination = match arg.to_str() {
        Some("--trial") => Destination::Trial(trial::Scenario::Approved),
        Some("--trial-conflict") => Destination::Trial(trial::Scenario::Conflict),
        Some("--trial-replaced") => Destination::Trial(trial::Scenario::Replaced),
        _ => Destination::Patch(Path::new(&arg)),
    };
    host(destination)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    #[test]
    fn patch_contains_every_change_and_only_three_lines_of_context() {
        let before = "hidden\na\nb\nc\nold\nd\ne\nf\nother\n";
        let after = before.replace("old", "new");
        let patch = crate::diff(before, &after).unwrap();
        assert!(patch.ends_with("@@ -2,7 +2,7 @@\n a\n b\n c\n-old\n+new\n d\n e\n f\n"));
        assert!(!patch.contains("hidden") && !patch.contains("other"));
        assert!(crate::diff(before, &after.replace("hidden", "edited")).is_err());
        assert!(crate::diff(before, &after.replace("other\n", "")).is_err());
        assert!(crate::diff(before, before).is_err());
    }

    #[test]
    fn boundary_lines_have_exact_ranges() {
        for after in ["first\nb\n", "a\nlast\n"] {
            let patch = crate::diff("a\nb\n", after).unwrap();
            assert!(patch.contains("@@ -1,2 +1,2 @@\n"));
        }
        assert!(crate::diff("a\n", "missing newline").is_err());
    }
}
