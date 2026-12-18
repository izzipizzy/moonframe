//! Offline Latest workers. The gate keeps the stale wake in the mailbox
//! until Rune has polled, even if the successor could finish immediately.
use {
    crate::tests::inbox::MARKERS,
    moonframe_core::{Data, ListSource, SharedList, perf::ProviderRevision},
    moonframe_providers::{Event, Handle, Publish, latest::Latest},
    std::{
        path::Path,
        sync::{Arc, mpsc},
        time::Duration,
    },
};

const WAIT: Duration = Duration::from_secs(5);

#[derive(Debug)]
struct Threads {
    owner: &'static str,
    inserted: usize,
    revision: ProviderRevision,
}

impl ListSource for Threads {
    fn len(&self) -> usize {
        100_000 + self.inserted
    }

    fn revision(&self) -> u64 {
        self.revision.generation
    }

    fn get(&self, index: usize) -> Option<Data> {
        if index >= self.len() {
            return None;
        }
        let id = match index.checked_sub(self.inserted) {
            Some(old) => format!("thread/{old}"),
            None => format!("new/{index}"),
        };
        let marker = MARKERS
            .iter()
            .find(|m| m.owner == self.owner && m.revision == self.revision)
            .unwrap();
        Some(Data::map([
            ("name", Data::String(id.clone())),
            ("id", Data::String(id)),
            ("preview", Data::from(marker.preview)),
        ]))
    }
}

pub(crate) struct Feed {
    job: Latest<usize>,
    ready: mpsc::Receiver<()>,
    gate: mpsc::Sender<()>,
}

impl Feed {
    pub(crate) fn start(owner: &'static str, events: mpsc::Sender<Event>) -> Self {
        let handle = Handle::with_publish(
            owner,
            Path::new("."),
            Data::Nil,
            Arc::new(move |event| events.send(event).unwrap()),
            Publish::Latest,
        );
        let (sent, ready) = mpsc::channel();
        let (gate, wait) = mpsc::channel();
        let job = Latest::start(
            owner,
            0,
            move |inserted, rev, _| {
                let revision = rev.stamp();
                if revision.request == 3 {
                    wait.recv_timeout(WAIT).ok()?;
                }
                Some(SharedList::new(Arc::new(Threads {
                    owner,
                    inserted,
                    revision,
                })))
            },
            move |rows, rev| {
                handle.publish_revision(rows.into(), rev);
                sent.send(()).unwrap();
            },
        )
        .unwrap();
        let feed = Self { job, ready, gate };
        feed.wait();
        feed
    }

    pub(crate) fn wait(&self) {
        self.ready.recv_timeout(WAIT).unwrap();
    }

    pub(crate) fn request(&self, prepend: usize) {
        self.job.trigger().update(|n| *n = prepend);
    }

    pub(crate) fn release(&self) {
        self.gate.send(()).unwrap();
        self.wait();
    }
}
