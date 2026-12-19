//! Run with cargo test --release -p moonframe-desktop --test dispatch_bench -- --ignored --nocapture.
//! CPU work only. No audio, GPU or presentation timestamps.
#![allow(clippy::unwrap_used)]
use {
    moonframe_core::{Data, ListSource, SharedList},
    moonframe_desktop::{
        AdmittedInput, BytesSource, CommandHandler, CommandSpec, DesktopClient, Error, Invocation,
        ObjectRef, Registry, Reporter, RequestId, State,
    },
    std::{
        hint::black_box,
        sync::Arc,
        time::{Duration, Instant},
    },
};

struct Sink;
impl CommandHandler for Sink {
    fn start(&self, input: AdmittedInput, op: Reporter) -> Result<(), Error> {
        black_box(input.open()?);
        assert!(op.running());
        assert!(op.complete());
        Ok(())
    }
}

#[derive(Debug)]
struct Rows(u64);
impl ListSource for Rows {
    fn len(&self) -> usize {
        10_000
    }

    fn revision(&self) -> u64 {
        self.0
    }

    fn get(&self, index: usize) -> Option<Data> {
        (index < self.len()).then(|| Data::Integer(((index as u64 + self.0) % 10_000) as i64))
    }
}

fn report(name: &str, mut times: Vec<Duration>) {
    let first = times[0];
    times.sort_unstable();
    let percentile = |p| times[(times.len() - 1) * p / 100usize];
    let over = times.iter().filter(|t| t.as_micros() > 8333).count();
    println!(
        "{name} first {first:?} p50 {:?} p95 {:?} p99 {:?} over 8.33 ms {over}",
        percentile(50),
        percentile(95),
        percentile(99)
    );
}

#[test]
#[ignore = "release timing of dispatch, 16 subscriptions and a virtual listing"]
fn closed_palette_dispatch() {
    let registry = Registry::new();
    let player = registry
        .register("player", CommandSpec::play_wav(), Arc::new(Sink))
        .unwrap();
    let mut calls = vec![];
    let mut subscribers = vec![];
    let mut updates = vec![];
    for revision in 1..=500 {
        let client = registry.client();
        let source = BytesSource::wav("sample.wav", vec![0; 128]).unwrap();
        let object = ObjectRef::wav("cabinet", "fs", &revision.to_string()).unwrap();
        let _grant = registry
            .offer(&client, &player, object.clone(), Arc::new(source))
            .unwrap();
        let start = Instant::now();
        let target = client.discover(&object).unwrap().remove(0).target;
        let op = client
            .invoke(Invocation {
                request: RequestId::random(),
                target,
                object: Some(object),
            })
            .unwrap();
        calls.push(start.elapsed());
        let start = Instant::now();
        for _ in 0..16 {
            let mut subscription = client.watch(op, 0).unwrap();
            assert_eq!(subscription.recv().unwrap().state, State::Completed);
        }
        subscribers.push(start.elapsed());
        let start = Instant::now();
        let rows = SharedList::new(Arc::new(Rows(revision)));
        for i in 5000..5062 {
            black_box(rows.get(i).unwrap());
        }
        updates.push(start.elapsed());
    }
    report("discover and invoke", calls);
    report("16 late subscriptions", subscribers);
    report("one 62-row viewport of 10,000", updates);
}
