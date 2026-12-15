//! Offline native feeds. A gate holds the successor until the foreground
//! has drained the stale wake. No sleeps or external provider process.
use {
    crate::Result,
    moonframe_core::{Data, ListSource, SharedList, perf::ProviderInput},
    moonframe_providers::{Event, Handle, Newest, Publish, latest::Latest},
    std::{
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        time::Duration,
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

pub(crate) struct Feed {
    reads: Arc<AtomicUsize>,
    job: Latest<usize>,
    events: mpsc::Receiver<Event>,
    release: mpsc::Sender<()>,
}

impl Feed {
    pub(crate) fn start(owner: &'static str) -> Result<Self> {
        let (send, events) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let reads = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&reads);
        let handle = Handle::with_publish(
            owner,
            Path::new("."),
            Data::Nil,
            Arc::new(move |event| {
                let _ = send.send(event);
            }),
            Publish::Latest,
        );
        let job = Latest::start(
            owner,
            0,
            move |inserted, revision, _| {
                let revision = revision.stamp().request;
                if revision == 3 {
                    gate.recv_timeout(WAIT).ok()?;
                }
                Some(SharedList::new(Arc::new(Threads {
                    inserted,
                    revision,
                    reads: Arc::clone(&counter),
                })))
            },
            move |rows, revision| handle.publish_revision(rows.into(), revision),
        )?;
        Ok(Self {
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

    pub(crate) fn wake(&self) -> Result<Newest> {
        let Event::Newest { newest, .. } = self.events.recv_timeout(WAIT)? else {
            return Err("missing versioned publication".into());
        };
        Ok(newest)
    }

    pub(crate) fn finish(&self) -> Result<Newest> {
        self.release.send(())?;
        self.wake()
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
