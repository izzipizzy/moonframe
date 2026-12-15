//! One pending notification per latest-only provider. Keep the revision
//! with the payload through replacement, all the way to the UI thread.
use {
    crate::{Context, Event, Events, Newest, Publish, latest::Revision},
    moonframe_core::Data,
    std::sync::{
        Arc, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Debug)]
pub(crate) struct Packet {
    data: Data,
    revision: Option<Revision>,
}

impl Newest {
    /// Takes the newest value still current when the host drains the event.
    pub fn take(&self) -> Option<Data> {
        self.take_with_revision().map(|(data, _)| data)
    }

    /// The optional revision identifies the input of a Latest worker.
    /// Ordinary latest-only providers still deliver unversioned data.
    pub fn take_with_revision(
        &self,
    ) -> Option<(Data, Option<moonframe_core::perf::ProviderRevision>)> {
        self.take_with_input()
            .map(|(data, source)| (data, source.map(|input| input.revision)))
    }

    /// Drain once, preserving worker identity across delivery and restarts.
    pub fn take_with_input(&self) -> Option<(Data, Option<moonframe_core::perf::ProviderInput>)> {
        let packet = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        let stopped = self
            .stopped
            .as_ref()
            .is_some_and(|stop| stop.load(Ordering::Acquire));
        if let Some(revision) = &packet.revision {
            if stopped || revision.cancelled() {
                revision.mark("stale");
                return None;
            }
            revision.accept();
        } else if stopped {
            return None;
        }
        Some((packet.data, packet.revision.as_ref().map(Revision::input)))
    }

    fn put(&self, packet: Packet) -> bool {
        let previous = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(packet);
        if let Some(Packet {
            revision: Some(revision),
            ..
        }) = &previous
        {
            revision.mark("replaced");
        }
        previous.is_none()
    }
}

/// Publishes for one provider, from any of its threads.
#[derive(Clone)]
pub(crate) struct Publisher {
    pub(crate) name: String,
    events: Events,
    newest: Option<Newest>,
}

impl Publisher {
    pub(crate) fn new(name: String, events: Events, publish: Publish) -> Self {
        Self {
            name,
            events,
            newest: (publish == Publish::Latest).then(Newest::default),
        }
    }

    pub(crate) fn of(context: &Context) -> Self {
        context.publisher.clone()
    }

    /// A queued wake may outlive its run and reach the host after a restart.
    pub(crate) fn until_stopped(mut self, stop: &Arc<AtomicBool>) -> Self {
        if let Some(newest) = &mut self.newest {
            newest.stopped = Some(Arc::clone(stop));
        }
        self
    }

    pub(crate) fn publish(&self, data: Data) {
        self.publish_revision(data, None);
    }

    pub(crate) fn publish_revision(&self, data: Data, revision: Option<Revision>) {
        if let Some(rev) = &revision {
            if rev.cancelled() {
                rev.mark("stale");
                return;
            }
            rev.mark("published");
        }
        match &self.newest {
            None => {
                if let Some(rev) = revision {
                    rev.accept();
                }
                (self.events)(Event::Published {
                    provider: self.name.clone(),
                    data,
                });
            },
            Some(newest) => {
                if newest.put(Packet { data, revision }) {
                    (self.events)(Event::Newest {
                        provider: self.name.clone(),
                        newest: newest.clone(),
                    });
                }
            },
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{Data, Event, Publish, Publisher, latest::Latest},
        moonframe_core::perf::ProviderRevision,
        std::{
            sync::{Arc, mpsc},
            time::Duration,
        },
    };

    #[test]
    fn restarted_worker_uses_a_new_identity_even_for_the_same_revision() {
        let (send, events) = mpsc::channel();
        let publisher = Publisher::new(
            "filter".into(),
            Arc::new(move |event| send.send(event).unwrap()),
            Publish::Latest,
        );
        let start = || {
            let publisher = publisher.clone();
            Latest::start(
                "filter",
                (),
                |(), _, _| Some(Data::from("same")),
                move |data, rev| publisher.publish_revision(data, Some(rev)),
            )
            .unwrap()
        };
        let receive = || {
            let Event::Newest { newest, .. } = events.recv_timeout(Duration::from_secs(3)).unwrap()
            else {
                panic!("expected latest")
            };
            newest.take_with_input().unwrap().1.unwrap()
        };
        let first = start();
        let original = receive();
        first.trigger().invalidate(|_| {});
        let refreshed = receive();
        assert_eq!(original.worker, refreshed.worker);
        assert_eq!(original.revision.request, refreshed.revision.request);
        assert_ne!(original.revision.generation, refreshed.revision.generation);
        drop(first);
        let _second = start();
        let replacement = receive();
        assert!(original.worker.is_some() && replacement.worker.is_some());
        assert_ne!(original.worker, replacement.worker);
        assert_eq!(original.revision, replacement.revision);
    }

    #[test]
    fn rejects_an_answer_invalidated_after_wake_then_accepts_identical_data() {
        let wait = Duration::from_secs(3);
        let (send, events) = mpsc::channel();
        let (built, revisions) = mpsc::channel();
        let (go, pause) = mpsc::channel();
        let publisher = Publisher::new(
            "filter".into(),
            Arc::new(move |e| send.send(e).unwrap()),
            Publish::Latest,
        );
        let job = Latest::start(
            "filter",
            (),
            move |_, rev, _| {
                if rev.stamp().request == 2 {
                    pause.recv_timeout(wait).unwrap();
                }
                Some(Data::from("same"))
            },
            move |answer, rev| {
                publisher.publish_revision(answer, Some(rev.clone()));
                built.send(rev).unwrap();
            },
        )
        .unwrap();
        let event = || {
            let Event::Newest { newest, .. } = events.recv_timeout(wait).unwrap() else {
                panic!("expected latest")
            };
            newest
        };
        let first = event();
        let old = revisions.recv_timeout(wait).unwrap();
        job.trigger().update(|_| {});
        assert!(first.take().is_none());
        assert!(!old.accepted());
        go.send(()).unwrap();
        let second = event();
        let current = revisions.recv_timeout(wait).unwrap();
        assert_eq!(
            second.take_with_revision(),
            Some((
                Data::from("same"),
                Some(ProviderRevision {
                    request: 2,
                    generation: 2
                })
            ))
        );
        assert!(current.accepted());
        assert!(second.take().is_none());
    }

    #[test]
    fn replacement_carries_its_own_revision_and_teardown_invalidates_pending_work() {
        let wait = Duration::from_secs(3);
        let (send, events) = mpsc::channel();
        let (built, ready) = mpsc::channel();
        let publisher = Publisher::new(
            "filter".into(),
            Arc::new(move |e| send.send(e).unwrap()),
            Publish::Latest,
        );
        let job = Latest::start(
            "filter",
            1,
            |n, _, _| Some(Data::Integer(n)),
            move |data, rev| {
                publisher.publish_revision(data, Some(rev));
                built.send(()).unwrap();
            },
        )
        .unwrap();
        ready.recv_timeout(wait).unwrap();
        job.trigger().update(|n| *n = 2);
        ready.recv_timeout(wait).unwrap();
        let Event::Newest { newest, .. } = events.recv_timeout(wait).unwrap() else {
            panic!("expected latest")
        };
        assert!(events.try_recv().is_err());
        assert_eq!(
            newest.take_with_revision(),
            Some((
                Data::Integer(2),
                Some(ProviderRevision {
                    request: 2,
                    generation: 2
                })
            ))
        );
        job.trigger().update(|n| *n = 3);
        ready.recv_timeout(wait).unwrap();
        drop(job);
        assert_eq!(newest.take_with_revision(), None);
    }
}
