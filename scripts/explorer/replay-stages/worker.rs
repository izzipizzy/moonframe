//! The existing host console and shipped component, driven by the core wake queue.
#[path = "../../moonframe/examples/review/controller.rs"]
mod review_controller;
#[path = "../../moonframe/examples/review/scale.rs"]
mod scale;

use {
    moonframe_core::{Data, Workspace},
    std::{
        sync::{Arc, mpsc},
        time::Duration,
    },
};

#[test]
fn replay_stages() {
    let case = scale::Case::current();
    let dir = case.project();
    let path = dir.path().join(scale::FILE);
    let mut ws = Workspace::open_for_window(
        dir.path(),
        false,
        None,
        [("messaging".to_owned(), true)].into(),
    );
    let (tx, replies) = mpsc::channel();
    let (mut agent, pipe) = case.connect(dir.path(), move |line| tx.send(line).unwrap());
    let (wake, wakes) = mpsc::channel();
    agent.install(&mut ws, Arc::new(move || wake.send(()).unwrap()));
    let limit = Duration::from_secs(10);
    case.journey(
        &mut ws,
        (&path, pipe),
        |ws, count| {
            for _ in 0..count {
                wakes.recv_timeout(limit).unwrap();
                agent.drain(ws);
            }
            replies.recv_timeout(limit).unwrap()
        },
        |ws, label| {
            let (peer, id) = label.split_once(' ').unwrap();
            ws.send(peer, peer, Data::map([("select", Data::from(id))]));
        },
        Workspace::reload,
        |ws, selection, prefix| case.check(ws, selection, prefix),
    );
}
