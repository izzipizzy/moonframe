//! One FIFO writer. Progress is coalesced on that worker. A conflict owns
//! a one-shot reply, scoped to both the job and its current item.
use {
    crate::{
        Provider,
        ops::jobs::Retry,
        workers::{Event, Transfer},
    },
    moonframe_core::{Data, ListSource, SharedList},
    serde_json::Value,
    std::{
        collections::VecDeque,
        io,
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{self, Sender},
        },
        time::{Duration, Instant},
    },
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Decision {
    Keep,
    Skip,
    Replace,
}

pub(crate) struct Update {
    id: i64,
    item: usize,
    data: Data,
    reply: Option<Sender<Decision>>,
}

#[derive(Debug)]
struct Outcomes {
    id: i64,
    rows: Vec<Data>,
}
impl ListSource for Outcomes {
    fn revision(&self) -> u64 {
        self.id as u64
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn get(&self, index: usize) -> Option<Data> {
        self.rows.get(index).cloned()
    }
}

pub(crate) struct Finished {
    pub id: i64,
    pub result: Result<(), String>,
    pub receipt: Option<Data>,
    pub retry: Option<Retry>,
    pub summary: Data,
    pub trash_count: usize,
}

pub(crate) struct Task {
    pub transfer: Transfer,
    pub id: i64,
    pub stop: Arc<AtomicBool>,
    pub interactive: bool,
    pub trash: PathBuf,
}

#[derive(Default)]
pub(crate) struct Meter {
    pub id: i64,
    pub stop: Arc<AtomicBool>,
    pub interactive: bool,
    pub events: Option<Sender<Event>>,
    pub action: &'static str,
    pub total: usize,
    pub completed: usize,
    pub skipped: usize,
    pub name: String,
    pub destination: String,
    pub bytes: u64,
    pub outcomes: Vec<Data>,
    last: Option<Instant>,
}

impl Meter {
    pub fn new(task: &Task, events: Sender<Event>) -> Self {
        Self {
            id: task.id,
            stop: task.stop.clone(),
            interactive: task.interactive,
            events: Some(events),
            ..Self::default()
        }
    }

    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn advance(&mut self, bytes: usize) -> io::Result<()> {
        if self.cancelled() {
            return Err(io::Error::other("Canceled"));
        }
        self.bytes += bytes as u64;
        if self.events.is_some()
            && self
                .last
                .is_none_or(|last| last.elapsed() >= Duration::from_millis(100))
        {
            self.send("running", None, false)?;
            self.last = Some(Instant::now());
        }
        Ok(())
    }

    fn data(&self, phase: &str) -> Data {
        Data::map([
            ("id", self.id.into()),
            ("action", self.action.into()),
            ("phase", phase.into()),
            ("item", (self.outcomes.len() as i64).into()),
            ("destination", self.destination.clone().into()),
            ("name", self.name.clone().into()),
            ("done", (self.completed as i64).into()),
            ("total", (self.total as i64).into()),
            ("skipped", (self.skipped as i64).into()),
            ("size", crate::dir::format_size(self.bytes).into()),
        ])
    }

    fn send(&self, phase: &str, reply: Option<Sender<Decision>>, replace: bool) -> io::Result<()> {
        let mut data = self.data(phase);
        if let Data::Map(fields) = &mut data {
            fields.insert("replace".into(), replace.into());
        }
        let update = Update {
            id: self.id,
            item: self.outcomes.len(),
            data,
            reply,
        };
        self.events
            .as_ref()
            .ok_or(io::ErrorKind::BrokenPipe)?
            .send(Event::Progress(update))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    pub fn conflict(&mut self, replace: bool) -> Result<Decision, String> {
        if !self.interactive {
            return Ok(Decision::Keep);
        }
        let (tx, rx) = mpsc::channel();
        self.send("conflict", Some(tx), replace)
            .map_err(|e| e.to_string())?;
        let decision = rx.recv().map_err(|_| "Canceled")?;
        self.last = None;
        self.advance(0).map_err(|e| e.to_string())?;
        Ok(decision)
    }

    pub fn record(&mut self, path: &Path, target: Option<&Path>, status: &str) {
        self.outcomes.push(Data::map([
            ("source", path.to_string_lossy().into_owned().into()),
            (
                "target",
                target.map_or(Data::Nil, |p| p.to_string_lossy().into_owned().into()),
            ),
            ("status", status.to_owned().into()),
        ]));
    }

    pub fn finish(self, phase: &str, retry: bool) -> Data {
        let mut data = self.data(phase);
        if let Data::Map(fields) = &mut data {
            fields.insert("retry".into(), retry.into());
            fields.insert(
                "results".into(),
                Data::VirtualList(SharedList::new(Arc::new(Outcomes {
                    id: self.id,
                    rows: self.outcomes,
                }))),
            );
        }
        data
    }
}

#[derive(Default)]
pub(crate) struct Operations {
    next: i64,
    active: Option<Update>,
    pending: VecDeque<(i64, Arc<AtomicBool>)>,
    results: VecDeque<Finished>,
    pub trash_count: usize,
}
impl Operations {
    pub fn view(&self) -> Data {
        self.active
            .as_ref()
            .map(|u| u.data.clone())
            .or_else(|| self.results.front().map(|r| r.summary.clone()))
            .unwrap_or(Data::Nil)
    }

    pub fn update(&mut self, update: Update) {
        if self
            .pending
            .front()
            .is_some_and(|(id, stop)| *id == update.id && !stop.load(Ordering::Relaxed))
        {
            self.active = Some(update);
        }
    }

    pub fn finish(&mut self, finished: Finished) {
        self.active = None;
        self.pending.pop_front();
        self.trash_count = finished.trash_count;
        if finished.summary != Data::Nil {
            self.results
                .retain(|job| job.summary.get("phase").and_then(Data::as_str) != Some("complete"));
            self.results.push_front(finished);
            self.results.truncate(8);
        }
    }
}

impl Drop for Operations {
    fn drop(&mut self) {
        for (_, stop) in &self.pending {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Provider {
    pub(crate) fn enqueue(&mut self, transfer: Transfer) -> Result<(), String> {
        let workers = self.workers.as_ref().ok_or("filesystem not started")?;
        self.operations.next += 1;
        let id = self.operations.next;
        let stop = Arc::new(AtomicBool::new(false));
        workers.enqueue(Task {
            transfer,
            id,
            stop: stop.clone(),
            interactive: self.exchange.owner.is_some(),
            trash: crate::ops::default_trash_dir(&self.home),
        })?;
        self.operations.pending.push_back((id, stop));
        self.transfers += 1;
        Ok(())
    }

    pub(crate) fn operation(&mut self, request: &Value) -> Result<bool, String> {
        let id = request["id"].as_i64().ok_or("Missing transfer id")?;
        let action = request["action"]
            .as_str()
            .ok_or("Missing transfer action")?;
        let ops = &mut self.operations;
        if matches!(action, "dismiss" | "retry") {
            let Some(index) = ops.results.iter().position(|r| r.id == id) else {
                return Ok(false);
            };
            if action == "retry" {
                let Some(retry) = ops.results.get(index).and_then(|r| r.retry.clone()) else {
                    return Ok(false);
                };
                self.enqueue(Transfer::Retry(retry))?;
            }
            self.operations.results.remove(index);
            return Ok(true);
        }
        let Some(update) = ops.active.as_mut().filter(|u| u.id == id) else {
            return Ok(false);
        };
        if action == "cancel" {
            if let Some((_, stop)) = ops.pending.front() {
                stop.store(true, Ordering::Relaxed);
            }
            update.reply.take();
            if let Data::Map(fields) = &mut update.data {
                fields.insert("phase".into(), "canceling".into());
            }
            return Ok(true);
        }
        if request["item"].as_u64() != Some(update.item as u64) {
            return Ok(false);
        }
        let decision = match action {
            "keep" => Decision::Keep,
            "skip" => Decision::Skip,
            "replace" => Decision::Replace,
            _ => return Err("Unknown conflict choice".into()),
        };
        if let Some(reply) = update.reply.take() {
            let _ = reply.send(decision);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
