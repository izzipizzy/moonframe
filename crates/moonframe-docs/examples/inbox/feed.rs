//! Offline native feeds. A gate holds the successor until the foreground
//! has drained the stale wake. No sleeps or external provider process.
use {
    crate::{Result, stages::Stages},
    moonframe_core::{Data, ListSource, SharedList, perf::ProviderInput},
    moonframe_providers::{Event, Handle, Newest, Publish, latest::Latest},
    std::{
        path::Path,
        sync::{
            Arc, OnceLock,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    },
};

const WAIT: Duration = Duration::from_secs(5);
pub(crate) const COUNT: usize = 100_000;

#[derive(Debug)]
struct Threads {
    inserted: usize,
    revision: u64,
    reads: Arc<AtomicUsize>,
}

impl ListSource for Threads {
    fn len(&self) -> usize {
        COUNT + self.inserted
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn get(&self, index: usize) -> Option<Data> {
        if index >= self.len() {
            return None;
        }
        self.reads.fetch_add(1, Ordering::Relaxed);
        let id = match index.checked_sub(self.inserted) {
            Some(old) => format!("thread/{old}"),
            None => format!("new/{index}"),
        };
        Some(Data::map([
            ("id", Data::String(id)),
            ("name", Data::from("Same name")),
            ("preview", Data::from("Synthetic message")),
            ("unread", Data::Integer(2)),
        ]))
    }
}

// Each worker builds request 2 once. Only the left worker also builds 3.
#[derive(Default)]
struct Starts {
    second: OnceLock<(Instant, ProviderInput)>,
    released: OnceLock<(Instant, ProviderInput)>,
}

pub(crate) struct Feed {
    owner: &'static str,
    starts: Option<Arc<Starts>>,
    reads: Arc<AtomicUsize>,
    job: Latest<usize>,
    events: mpsc::Receiver<(Event, Option<Instant>)>,
    release: mpsc::Sender<()>,
}

impl Feed {
    pub(crate) fn start(owner: &'static str, timed: bool) -> Result<Self> {
        let (send, events) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let reads = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&reads);
        let starts = timed.then(|| Arc::new(Starts::default()));
        let worker = starts.clone();
        let handle = Handle::with_publish(
            owner,
            Path::new("."),
            Data::Nil,
            Arc::new(move |event| {
                let _ = send.send((event, timed.then(Instant::now)));
            }),
            Publish::Latest,
        );
        let job = Latest::start(
            owner,
            0,
            move |inserted, revision, _| {
                let request = revision.stamp().request;
                if request == 3 {
                    gate.recv_timeout(WAIT).ok()?;
                }
                if let Some(starts) = &worker
                    && request != 1
                {
                    let start = if request == 2 {
                        &starts.second
                    } else {
                        &starts.released
                    };
                    start.set((Instant::now(), revision.input())).ok()?;
                }
                Some(SharedList::new(Arc::new(Threads {
                    inserted,
                    revision: request,
                    reads: Arc::clone(&counter),
                })))
            },
            move |rows, revision| handle.publish_revision(rows.into(), revision),
        )?;
        Ok(Self {
            owner,
            starts,
            reads,
            job,
            events,
            release,
        })
    }

    pub(crate) fn reads(&self) -> usize {
        self.reads.load(Ordering::Relaxed)
    }

    pub(crate) fn request(&self, inserted: usize) {
        self.job.trigger().update(|input| *input = inserted);
    }

    pub(crate) fn wake(&self, request: u64, stages: &mut Stages) -> Result<Newest> {
        if request == 3 {
            self.release.send(())?;
        }
        let (event, notified) = self.events.recv_timeout(WAIT)?;
        let Event::Newest { newest, provider } = event else {
            return Err("missing versioned publication".into());
        };
        if provider != self.owner {
            return Err("wrong inbox notification".into());
        }
        if let Some(starts) = &self.starts
            && request != 1
        {
            let received = Instant::now();
            let (name, start) = match request {
                3 => (self.owner, &starts.released),
                2 if self.owner == "left" => ("stale", &starts.second),
                _ => (self.owner, &starts.second),
            };
            let &(built, input) = start.get().ok_or("missing worker timing")?;
            if input.revision.request != request || input.revision.generation != request {
                return Err("wrong worker counters".into());
            }
            stages.at(name, "schedule_ns", built)?;
            stages.at(name, "publish_ns", notified.ok_or("missing notification")?)?;
            stages.at(name, "notify_ns", received)?;
        }
        Ok(newest)
    }
}

pub(crate) fn accept(wake: Newest, request: u64) -> Result<(Data, ProviderInput)> {
    let Some((data, Some(stamp))) = wake.take_with_input() else {
        return Err("lost current result".into());
    };
    if stamp.revision.request != request || stamp.revision.generation != request {
        return Err(format!("unexpected revision {stamp:?}").into());
    }
    Ok((data, stamp))
}
