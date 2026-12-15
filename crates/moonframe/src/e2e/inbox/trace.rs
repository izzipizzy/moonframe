//! Check the actual interaction events in dispatch order, independent of wall-clock jumps.
use {
    std::{
        collections::BTreeMap,
        fmt::Debug,
        sync::{Arc, Mutex},
        thread::ThreadId,
    },
    tracing::{Event, Subscriber, field::Field},
    tracing_subscriber::{
        Layer,
        layer::{Context, SubscriberExt},
    },
};

type Fields = BTreeMap<&'static str, String>;

#[derive(Clone, Default)]
pub(super) struct Trace(Arc<Mutex<Vec<Fields>>>);

impl<S: Subscriber> Layer<S> for Trace {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if event.metadata().fields().field("stage").is_none() {
            return;
        }
        let mut fields = Fields::new();
        event.record(&mut |field: &Field, value: &dyn Debug| {
            fields.insert(
                field.name(),
                format!("{value:?}").trim_matches('"').to_owned(),
            );
        });
        self.0.lock().unwrap().push(fields);
    }
}

impl Trace {
    // Subscribe after the first worker publications so tracing refreshes
    // interest in the shared revision callsite on this thread.
    pub(super) fn install(&self) -> tracing::subscriber::DefaultGuard {
        tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_env_filter("moonframe::interaction=trace")
                .without_time()
                .with_ansi(false)
                .with_test_writer()
                .finish()
                .with(self.clone()),
        )
    }

    pub(super) fn take(&self) -> Vec<Fields> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    pub(super) fn check(&self, id: u64, [left, right]: [ThreadId; 2]) {
        let events = self.take();
        let (stale, events) = events.split_first().unwrap();
        assert_eq!(stale["stage"], "stale");
        assert_eq!(stale["scope"], "left");
        assert_eq!(stale["request"], "2");
        let mut winners = events.split_inclusive(|event| event["stage"] == "painted_scene");
        for (owner, worker, request) in [("right", right, 2), ("left", left, 3)] {
            let events = winners.next().unwrap();
            let stages: Vec<_> = events.iter().map(|event| event["stage"].as_str()).collect();
            assert_eq!(
                stages,
                [
                    "accepted",
                    "applied",
                    "delivery_done",
                    "build_entry",
                    "painted_scene"
                ],
                "{events:?}"
            );
            for event in &events[..3] {
                assert_eq!(event["scope"], owner);
                assert_eq!(event["worker"], format!("Some({worker:?})"));
                assert_eq!(event["dispatch"], "None");
                assert_eq!(event["request"], request.to_string());
                assert_eq!(event["generation"], request.to_string());
            }
            assert_eq!(events[2]["drawn"], "1");
            for event in &events[2..] {
                assert_eq!(event["renderer"], "gpui");
                assert_eq!(event["window"], id.to_string());
            }
            for event in &events[..4] {
                assert!(event["at_us"].parse::<u128>().unwrap() > 0);
            }
        }
        assert!(winners.next().is_none());
    }
}
