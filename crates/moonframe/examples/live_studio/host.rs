//! Trusted local shell only. A planner returns editable properties. It
//! never receives a review ticket or decides which component to write.
use {
    crate::{
        edit::{self, Spec},
        review::{Pick, Reviewer},
    },
    moonframe_core::{Data, SHELL},
    moonframe_providers::{Handle, Native, to_json},
    serde_json::{Value, json},
    std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    },
};

struct Pending {
    pick: Pick,
    ticket: String,
    original: Spec,
    candidate: Spec,
    reverse: bool,
    sample: Value,
    answer: String,
}

#[derive(Default)]
struct History {
    current: Spec,
    previous: Vec<Spec>,
}

struct Session {
    reviewer: Reviewer,
    model: Option<PathBuf>,
    files: History,
    inbox: History,
    pending: Option<Pending>,
    seq: u64,
}

impl Session {
    fn reply(&self, app: &str, phase: &str, answer: &str) -> Value {
        let undo = json!({"files": !self.files.previous.is_empty(), "inbox": !self.inbox.previous.is_empty()});
        json!({
            "phase": phase, "app": app, "answer": answer, "seq": self.seq,
            "mode": if self.model.is_some() { "model" } else { "local" },
            "files": self.files.current.json(), "inbox": self.inbox.current.json(),
            "undo": undo[app], "canUndo": undo, "reverse": false
        })
    }

    fn receive(&mut self, msg: Value) -> Value {
        self.seq += 1;
        let app = if msg["app"] == "inbox" {
            "inbox"
        } else {
            "files"
        };
        self.handle(&msg)
            .unwrap_or_else(|reason| self.reply(app, "error", &reason))
    }

    fn handle(&mut self, msg: &Value) -> Result<Value, String> {
        let op = msg["op"].as_str().ok_or("Missing operation")?;
        let pending = self.pending.take();
        let (app, component, history) = match msg["app"].as_str() {
            Some("files") => ("files", "file-line", &mut self.files),
            Some("inbox") => ("inbox", "message-line", &mut self.inbox),
            _ => return Err("Unknown app".into()),
        };
        if op == "status" {
            return Ok(self.reply(app, "ready", "Select a row to inspect it."));
        }
        let width = msg["width"]
            .as_u64()
            .filter(|n| (180..=420).contains(n))
            .ok_or("Unsupported width")?;
        let id = msg["id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .ok_or("Select a row first")?;
        let pick = Pick {
            app,
            component,
            id: id.into(),
            width: width as u32,
        };
        let current = history.current;
        let pending = || {
            pending
                .filter(|p| p.pick == pick && p.original == current && msg["ticket"] == p.ticket)
                .ok_or("Review expired. Preview again.")
        };
        if matches!(op, "approve" | "decline") {
            let change = pending()?;
            if op == "decline" {
                return Ok(self.reply(app, "declined", "Discarded the preview. Source unchanged."));
            }
            self.reviewer.review(
                &pick,
                current,
                change.candidate.source(),
                Some(change.sample),
            )?;
            history.current = change.candidate;
            if change.reverse {
                history.previous.pop();
                return Ok(self.reply(app, "undone", "Restored the previous Luau component."));
            }
            if history.previous.len() >= 32 {
                history.previous.remove(0);
            }
            history.previous.push(current);
            return Ok(self.reply(app, "applied", "Saved the component in this session."));
        }
        let mut reverse = op == "undo";
        let (answer, candidate) = match op {
            "sample" => {
                let change = pending()?;
                reverse = change.reverse;
                (change.answer, Some(change.candidate))
            },
            "undo" => (
                "Review the previous layout with your current selection.".into(),
                Some(*history.previous.last().ok_or("Nothing to undo")?),
            ),
            "preview" => (
                "Review these properties for all rows.".into(),
                Some(Spec::from_json(&msg["spec"])?),
            ),
            "ask" => {
                let line = self.reviewer.verify(pick.clone(), current)?;
                let (mut reply, candidate) = edit::plan(
                    &current,
                    msg["request"].as_str().ok_or("Missing request")?,
                    pick.width,
                    self.model.as_deref(),
                )?;
                if candidate.is_none()
                    && let Some(site) = line
                {
                    reply.push_str(&format!(" Live width rule at main.luau line {site}."));
                }
                (reply, candidate)
            },
            _ => return Err("Unknown command".into()),
        };
        let Some(candidate) = candidate else {
            return Ok(self.reply(app, "answer", &answer));
        };
        let (before, after) = (current.source(), candidate.source());
        if before == after {
            return Ok(self.reply(app, "answer", "No change to review."));
        }
        let sample = self.reviewer.review(&pick, current, after.clone(), None)?;
        let ticket = self.seq.to_string();
        let mut reply = self.reply(app, "preview", &answer);
        reply["ticket"] = json!(ticket);
        reply["reverse"] = json!(reverse);
        reply["candidate"] = candidate.json();
        reply["before"] = json!(before);
        reply["after"] = json!(after);
        reply["sample"] = sample.clone();
        self.pending = Some(Pending {
            sample,
            answer,
            pick,
            ticket,
            original: current,
            candidate,
            reverse,
        });
        Ok(reply)
    }
}

// Provider restarts within the same private window retain its edit history.
// Only provider workers ever acquire this mutex.
#[derive(Clone)]
pub struct Studio(Arc<Mutex<Session>>);

impl Studio {
    pub fn new(reviewer: Reviewer, model: Option<PathBuf>) -> Self {
        Self(Arc::new(Mutex::new(Session {
            reviewer,
            model,
            files: History::default(),
            inbox: History::default(),
            pending: None,
            seq: 0,
        })))
    }
}

impl Native for Studio {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        let mut session = self.0.lock().map_err(|_| "Studio is unavailable")?;
        host.publish_json(&session.receive(json!({"app":"files","op":"status"})));
        Ok(())
    }

    fn tick(&mut self, _: &Handle) {}

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        if from == SHELL
            && let Ok(mut session) = self.0.lock()
        {
            host.publish_json(&session.receive(to_json(&message)));
        }
    }
}
