//! Local developer console. Only the Rust host can send work to this queue.
use {
    moonframe_core::{CaptureError, CaptureGrant, Node, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            WindowAgent,
            proposal::module::{LocalPreview, LocalReview},
        },
    },
    std::{
        fs,
        io::{self, BufRead, Write},
        path::PathBuf,
        sync::{
            Arc,
            mpsc::{self, Receiver, SyncSender},
        },
        time::{Duration, Instant},
    },
};

/// The launching Rust example fixes the program, grants and expected tree delta.
/// Terminal commands supply no code, paths or grants.
pub struct Policy {
    pub file: &'static str,
    pub source: &'static str,
    pub name: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub inputs: &'static [CaptureGrant<'static>],
    pub greeting: &'static str,
    pub scope: &'static str,
    pub unavailable: &'static str,
    pub rejected: &'static str,
    pub eligible: fn(&Workspace) -> Option<()>,
    pub transform: fn(usize, &mut Node, &str, &str) -> bool,
}

type Wake = Arc<dyn Fn() + Send + Sync>;
type Call = Box<dyn FnOnce(&mut Host, &Workspace) + Send>;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
struct Host {
    pending: Option<LocalReview>,
    ready: Option<LocalPreview>,
}

pub struct Console {
    policy: &'static Policy,
    send: SyncSender<Call>,
    wake: Receiver<Wake>,
    root: PathBuf,
}

pub fn attach(root: PathBuf, policy: &'static Policy) -> (WindowAgent, Console) {
    let (bind, wake) = mpsc::sync_channel(1);
    let (send, requests) = mpsc::sync_channel::<Call>(1);
    let mut host = Host::default();
    let agent = WindowAgent::local_host(
        move |notify| {
            let _ = bind.try_send(notify);
        },
        move |ws| {
            if let Ok(request) = requests.try_recv() {
                request(&mut host, ws);
            }
        },
    );
    (agent, Console {
        policy,
        send,
        wake,
        root,
    })
}

struct Session {
    console: Console,
    wake: Wake,
    next: u64,
    ready: Option<u64>,
    applied: bool,
    changed: String,
}

// Only test drivers report phase costs. Keep clock reads and all logging out
// of the regular example's window callbacks.
fn timer() -> impl Fn() -> Duration {
    let start = cfg!(test).then(Instant::now);
    move || start.map_or(Duration::ZERO, |t| t.elapsed())
}

impl Session {
    // Blocking operations are confined to this terminal worker. Only the
    // bounded callback and a nonblocking reply run in the window.
    fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Host, &Workspace) -> T + Send + 'static,
    ) -> Result<T> {
        let (post, result) = mpsc::sync_channel(1);
        self.console
            .send
            .try_send(Box::new(move |host, ws| {
                let _ = post.try_send(work(host, ws));
            }))
            .map_err(|_| "closed")?;
        (self.wake)();
        result.recv().map_err(|_| "closed")
    }

    fn preview(&mut self, undo: bool) -> Result<String> {
        if self.ready.is_some() {
            return Err("decision pending");
        }
        if undo != self.applied {
            return Err("wrong direction");
        }
        let policy = self.console.policy;
        let (before, after, from, to, direction) = if undo {
            (
                self.changed.clone(),
                policy.source.to_owned(),
                policy.to,
                policy.from,
                "undo",
            )
        } else {
            (
                policy.source.to_owned(),
                self.changed.clone(),
                policy.from,
                policy.to,
                "apply",
            )
        };
        let (job, _capture, _collect) = self
            .call(move |host, ws| {
                let elapsed = timer();
                (policy.eligible)(ws)?;
                let draws = capture(ws, policy)?;
                let collected = elapsed();
                let (pending, job) =
                    LocalReview::prepare(ws, policy.name, before, after, draws).ok()?;
                host.pending = Some(pending);
                Some((job, elapsed(), collected))
            })?
            .ok_or(policy.unavailable)?;
        #[cfg(test)]
        let replay = Instant::now();
        let checked = job.run_checked(move |index, mut old, new| {
            if !(policy.transform)(index, &mut old, from, to) || &old != new {
                return Err(CaptureError::Unsupported);
            }
            Ok(())
        });
        #[cfg(test)]
        let replay = replay.elapsed();
        let next = self.next.checked_add(1).ok_or("limit")?;
        let _complete = self.call(move |host, ws| {
            let elapsed = timer();
            let pending = host.pending.take().ok_or("canceled")?;
            let result = checked.map_err(|_| policy.rejected)?;
            host.ready = Some(pending.finish(ws, result).map_err(|_| "stale preview")?);
            Ok::<_, &'static str>(elapsed())
        })??;
        #[cfg(test)]
        eprintln!(
            "review_timing id={next} capture_ns={} replay_ns={} collect_ns={} complete_ns={}",
            _capture.as_nanos(),
            replay.as_nanos(),
            _collect.as_nanos(),
            _complete.as_nanos()
        );
        self.next = next;
        self.ready = Some(next);
        Ok(format!(
            "ready {next} {direction} \"{from}\" -> \"{to}\" | {}approve {next} or decline {next}",
            policy.scope
        ))
    }

    fn decide(&mut self, id: u64, approve: bool) -> Result<String> {
        if self.ready != Some(id) {
            return Err("wrong review id");
        }
        if !approve {
            self.call(|host, _| host.ready = None)?;
            self.ready = None;
            return Ok(format!("declined {id}"));
        }
        let current = fs::read_to_string(self.console.root.join(self.console.policy.file))
            .map_err(|_| "unreadable baseline")?;
        self.ready = None;
        let patch = self.call(move |host, ws| host.ready.take()?.approve(ws, &current).ok())?;
        let Some(patch) = patch else {
            return Ok(format!("stale {id}"));
        };
        let receipt = commit_reviewed(
            self.console.root.clone(),
            &format!("component:{}", self.console.policy.name),
            patch,
            || {},
        )
        .map_err(|_| "commit unavailable")?;
        receipt
            .recv()
            .map_err(|_| "commit closed")?
            .map_err(|_| "write failed")?;
        self.applied = !self.applied;
        Ok(format!("written {id} | status checks the watcher reload"))
    }

    fn status(&self) -> Result<String> {
        let policy = self.console.policy;
        let expected = if self.applied {
            self.changed.clone()
        } else {
            policy.source.to_owned()
        };
        let loaded = self.call(move |_, ws| {
            let draws = capture(ws, policy)?;
            let evidence: Vec<_> = draws.iter().map(|(draw, grant)| (draw, *grant)).collect();
            ws.checked_component_path(policy.name, &expected, &evidence)
                .ok()
                .map(|_| ())
        })?;
        Ok(if loaded.is_none() {
            "reload unverified"
        } else if self.applied {
            "loaded applied"
        } else {
            "loaded original"
        }
        .to_owned())
    }

    fn command(&mut self, line: &str) -> Result<String> {
        let mut words = line.split_ascii_whitespace();
        match (words.next(), words.next(), words.next()) {
            (Some("preview"), None, None) => self.preview(false),
            (Some("undo"), None, None) => self.preview(true),
            (Some("status"), None, None) => self.status(),
            (Some(verb @ ("approve" | "decline")), Some(id), None) => {
                self.decide(id.parse().map_err(|_| "invalid id")?, verb == "approve")
            },
            _ => Err("use preview, approve ID, decline ID, status or undo"),
        }
    }
}

fn capture(
    ws: &Workspace,
    policy: &Policy,
) -> Option<Vec<(moonframe_core::ComponentCapture, CaptureGrant<'static>)>> {
    policy
        .inputs
        .iter()
        .copied()
        .map(|grant| {
            let revision = ws.component_revision(grant.owner, grant).ok()?;
            Some((
                ws.capture_component(grant.owner, &revision, grant).ok()?,
                grant,
            ))
        })
        .collect()
}

impl Console {
    /// Run on a dedicated terminal thread. EOF discards the decision channel.
    pub fn serve(self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        let policy = self.policy;
        let literal = format!("\"{}\"", policy.from);
        if policy.source.matches(&literal).count() != 1 {
            return Err(io::Error::other("ambiguous label"));
        }
        let changed = policy
            .source
            .replace(&literal, &format!("\"{}\"", policy.to));
        let wake = self
            .wake
            .recv()
            .map_err(|_| io::Error::other("window unavailable"))?;
        let mut session = Session {
            console: self,
            wake,
            next: 0,
            ready: None,
            applied: false,
            changed,
        };
        writeln!(output, "review connected | {}", policy.greeting)?;
        output.flush()?;
        for line in input.lines() {
            let line = line?;
            let answer = session
                .command(&line)
                .unwrap_or_else(|message| format!("error {message}"));
            writeln!(output, "review {answer}")?;
            output.flush()?;
        }
        Ok(())
    }
}
