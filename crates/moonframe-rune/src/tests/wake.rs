//! Drive the same channel and poll as a visible window, without an OS event loop.
use {
    crate::{
        poll, provider_events,
        tests::{FRAME, folder, interactions, open, shows},
    },
    moonframe_core::Data,
    moonframe_providers::{Handle, Publish, latest::Latest},
    std::{
        sync::{Arc, mpsc},
        time::Duration,
    },
    tracing::dispatcher,
};

#[test]
fn one_wake_drains_the_latest_publication_then_rests() {
    let app = folder(
        r#"return mod { view = function(_, app)
        return ui.text { app.feed or "empty" }
    end }"#,
    );
    let mut window = open(app.path());
    window.poll = Some(poll);
    window.frame(FRAME);
    assert!(shows(&window, "empty"));

    let (trace, records) = interactions::capture(&[
        "published",
        "wake_request",
        "replaced",
        "poll_entry",
        "mailbox_drain",
        "accepted",
    ]);
    // Separate subscribers keep revision tracing enabled even when the
    // worker first visits its callsite outside the delivery callback.
    let _trace = dispatcher::set_default(&trace.dispatch());
    let delivery = trace.dispatch();
    let (wake, wakes) = mpsc::channel();
    let (notify, events) = provider_events(Arc::new(move || wake.send(()).unwrap()));
    window.state.events = Some(events);
    let handle = Handle::with_publish("feed", app.path(), Data::Nil, notify, Publish::Latest);
    let (sent, published) = mpsc::channel();
    let worker = Latest::start(
        "feed",
        "first",
        |label, _, _| Some(Data::from(label)),
        move |data, revision| {
            dispatcher::with_default(&delivery, || handle.publish_revision(data, revision));
            sent.send(()).unwrap();
        },
    )
    .unwrap();
    let wait = || published.recv_timeout(Duration::from_secs(5)).unwrap();
    let next = |stage: &str| {
        let fields = records.try_recv().unwrap();
        assert_eq!(fields["stage"], stage);
        assert!(fields["at_us"].parse::<u128>().unwrap() > 0);
        if matches!(stage, "wake_request" | "poll_entry" | "mailbox_drain") {
            assert_eq!(fields["renderer"], "\"rune\"");
            if stage != "poll_entry" {
                assert_eq!(fields["provider"], "feed");
            }
        }
        fields
    };

    // Wait for each publication so only the mailbox can coalesce the pair.
    wait();
    next("published");
    next("wake_request");
    wakes.try_recv().unwrap();
    worker.trigger().update(|label| *label = "second");
    wait();
    let winner = next("published");
    assert_eq!(next("replaced")["request"], "1");
    assert!(wakes.try_recv().is_err());

    window.frame(FRAME);
    next("poll_entry");
    next("mailbox_drain");
    let accepted = next("accepted");
    assert_eq!(accepted["request"], "2");
    assert_eq!(accepted["worker"], winner["worker"]);
    assert!(shows(&window, "second"));

    let before = window.state.workspace().views_run();
    assert!(!window.update_if(|ui, tx| poll(ui, 0., tx)));
    next("poll_entry");
    assert_eq!(window.state.workspace().views_run(), before);
    assert_eq!(window.wake_deadline(), None);
    assert!(records.try_recv().is_err());
    assert!(wakes.try_recv().is_err());
}
