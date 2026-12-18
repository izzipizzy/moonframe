//! Real latest-only feeds, with each publication identifiable in the painted scene.
use {
    crate::e2e::inbox::OWNER,
    moonframe_core::{Data, ListSource, SharedList, perf::ProviderRevision},
    moonframe_providers::{Event, Handle, Publish, latest::Latest},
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
pub(super) const COUNT: usize = 100_000;

// The upper seven bits name a synthetic owner and worker stamp. The lower
// seventeen identify every thread, including all prepended rows.
pub(super) const COLORS: [[u8; 3]; 2] = [[36, 52, 68], [140, 156, 172]];

#[derive(Debug)]
struct Threads {
    side: usize,
    inserted: usize,
    stamp: ProviderRevision,
    reads: Arc<AtomicUsize>,
}

impl ListSource for Threads {
    fn len(&self) -> usize {
        COUNT + self.inserted
    }

    fn revision(&self) -> u64 {
        self.stamp.generation
    }

    fn get(&self, index: usize) -> Option<Data> {
        if index >= self.len() {
            return None;
        }
        self.reads.fetch_add(1, Ordering::Relaxed);
        let (id, number) = match index.checked_sub(self.inserted) {
            Some(old) => (format!("thread/{old}"), old),
            None => (format!("new/{index}"), COUNT + index),
        };
        assert_eq!(self.stamp.request, self.stamp.generation);
        let red = COLORS[self.side][usize::try_from(self.stamp.request).unwrap() - 1];
        let color = (usize::from(red) << 16) | number;
        Some(Data::map([
            ("id", Data::String(id)),
            ("name", Data::from("Same name")),
            ("preview", Data::from("Synthetic message")),
            ("color", Data::String(format!("#{color:06x}"))),
            ("unread", Data::Integer(2)),
        ]))
    }
}

pub(super) struct Feed {
    job: Latest<usize>,
    events: mpsc::Receiver<Event>,
    release: mpsc::Sender<()>,
    reads: Arc<AtomicUsize>,
}

impl Feed {
    pub(super) fn start(side: usize) -> Self {
        let (send, events) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let reads = Arc::new(AtomicUsize::new(0));
        let counter = reads.clone();
        let handle = Handle::with_publish(
            OWNER[side],
            Path::new("."),
            Data::Nil,
            Arc::new(move |event| {
                let _ = send.send(event);
            }),
            Publish::Latest,
        );
        let job = Latest::start(
            OWNER[side],
            0,
            move |inserted, revision, _| {
                let stamp = revision.stamp();
                if stamp.request == 3 {
                    gate.recv_timeout(WAIT).ok()?;
                }
                Some(SharedList::new(Arc::new(Threads {
                    side,
                    inserted,
                    stamp,
                    reads: counter.clone(),
                })))
            },
            move |rows, revision| handle.publish_revision(rows.into(), revision),
        )
        .unwrap();
        Self {
            job,
            events,
            release,
            reads,
        }
    }

    pub(super) fn reads(&self) -> usize {
        self.reads.load(Ordering::Relaxed)
    }

    pub(super) fn prepend(&self, count: usize) {
        self.job.trigger().update(|n| *n = count);
    }

    pub(super) fn wake(&self) -> Event {
        self.events.recv_timeout(WAIT).unwrap()
    }

    pub(super) fn finish(&self) -> Event {
        self.release.send(()).unwrap();
        self.wake()
    }
}
