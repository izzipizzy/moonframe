//! Capture selected interaction stages on the threads a test drives.
use {
    std::{collections::BTreeMap, sync::mpsc},
    tracing_subscriber::{Layer, layer::SubscriberExt},
};

type Fields = BTreeMap<&'static str, String>;
#[derive(Clone)]
pub(crate) struct Interactions {
    stages: &'static [&'static str],
    records: mpsc::Sender<Fields>,
}

pub(crate) fn capture(stages: &'static [&'static str]) -> (Interactions, mpsc::Receiver<Fields>) {
    let (records, events) = mpsc::channel();
    (Interactions { stages, records }, events)
}

impl Interactions {
    pub(crate) fn dispatch(&self) -> tracing::Dispatch {
        tracing::Dispatch::new(tracing_subscriber::registry().with(self.clone()))
    }
}

impl<S: tracing::Subscriber> Layer<S> for Interactions {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if event.metadata().target() != "moonframe::interaction" {
            return;
        }
        let mut fields = Fields::new();
        event.record(
            &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                fields.insert(field.name(), format!("{value:?}"));
            },
        );
        if let Some(stage) = fields.get_mut("stage") {
            *stage = stage.trim_matches('"').to_owned();
            if self.stages.contains(&stage.as_str()) {
                self.records.send(fields).unwrap();
            }
        }
    }
}
