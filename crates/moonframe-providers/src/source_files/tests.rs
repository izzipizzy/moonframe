use {
    crate::{
        Installed,
        source_files::{CAPACITY, SaveEvent, SourceFiles, execute},
    },
    moonframe_core::{Data, Devtools, MAX_SOURCE},
    std::{fs, path::Path, sync::mpsc, time::Duration},
};

const WAIT: Duration = Duration::from_secs(5);

fn read(path: &Path, ticket: i64) -> Devtools {
    Devtools::Read {
        path: path.to_str().unwrap().into(),
        reply: Data::map([("ticket", ticket.into())]),
    }
}

fn save(path: &Path, source: &str) -> Devtools {
    save_with_ticket(path, source, 1)
}

fn save_with_ticket(path: &Path, source: &str, ticket: i64) -> Devtools {
    Devtools::Save {
        path: path.to_str().unwrap().into(),
        text: source.into(),
        reply: Data::map([
            ("saved", path.to_str().unwrap().into()),
            ("ticket", ticket.into()),
        ]),
    }
}

#[test]
fn ordered_writes_reads_and_refusals_wake_the_host_after_completion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.luau");
    let (signal, wakes) = mpsc::channel();
    let service = SourceFiles::new(
        vec![dir.path().into()],
        |_| None,
        move || signal.send(()).unwrap(),
    )
    .unwrap();
    assert!(service.try_recv().is_none());
    service.submit(save(&path, "first")).unwrap();
    service.submit(read(&path, 1)).unwrap();
    service.submit(save(&path, "second")).unwrap();
    service.submit(read(&path, 2)).unwrap();
    for (n, expected) in [(1, "first"), (2, "second")] {
        wakes.recv_timeout(WAIT).unwrap();
        let write = service.try_recv().unwrap();
        assert_eq!(write.get("ok"), Some(&Data::Bool(true)));
        assert_eq!(write.get("saved"), write.get("written"));
        wakes.recv_timeout(WAIT).unwrap();
        let reply = service.try_recv().unwrap();
        assert_eq!(reply.get("ticket"), Some(&Data::Integer(n)));
        assert_eq!(reply.get("text"), Some(&Data::from(expected)));
    }
    for request in [
        read(&dir.path().join("not.txt"), 3),
        read(&dir.path().join("sub/../main.luau"), 4),
        read(Path::new("main.luau"), 5),
        save(&path, &"x".repeat(MAX_SOURCE + 1)),
    ] {
        service.submit(request).unwrap();
        wakes.recv_timeout(WAIT).unwrap();
        let reply = service.try_recv().unwrap();
        assert_eq!(reply.get("ok"), Some(&Data::Bool(false)));
        assert!(reply.get("text").is_none());
    }
    assert_eq!(fs::read_to_string(path).unwrap(), "second");
    assert!(service.try_recv().is_none());
}

#[test]
fn a_claimed_write_finishes_after_close_while_the_next_one_is_canceled() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    fs::write(&file, "initial").unwrap();
    let (events, receipts) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let (wake, wakes) = mpsc::channel();
    let service = SourceFiles::observe_saves(
        vec![dir.path().into()],
        |_| None,
        move || wake.send(()).unwrap(),
        move |ticket, event| {
            events.send((ticket, event)).unwrap();
            if event == SaveEvent::Started {
                gate.recv_timeout(WAIT).unwrap();
            }
        },
    )
    .unwrap();
    service
        .submit(save_with_ticket(&file, "accepted", 12))
        .unwrap();
    assert_eq!(
        receipts.recv_timeout(WAIT).unwrap(),
        (Some(12), SaveEvent::Started)
    );
    service
        .submit(save_with_ticket(&file, "skipped", 13))
        .unwrap();
    drop(service);
    assert_eq!(fs::read_to_string(&file).unwrap(), "initial");
    resume.send(()).unwrap();
    assert_eq!(
        receipts.recv_timeout(WAIT).unwrap(),
        (Some(12), SaveEvent::Written { closed: true })
    );
    assert_eq!(
        receipts.recv_timeout(WAIT).unwrap(),
        (Some(13), SaveEvent::Canceled)
    );
    assert_eq!(
        receipts.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(
        wakes.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "accepted");
}

#[test]
fn a_blocked_reply_does_not_hide_failures_or_the_remaining_cancellations() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    let (events, receipts) = mpsc::channel();
    let (wake, wakes) = mpsc::channel();
    let service = SourceFiles::observe_saves(
        vec![dir.path().into()],
        |_| None,
        move || wake.send(()).unwrap(),
        move |ticket, event| events.send((ticket, event)).unwrap(),
    )
    .unwrap();
    fs::write(&file, "initial").unwrap();
    for _ in 0..CAPACITY {
        service.submit(read(&file, 1)).unwrap();
        wakes.recv_timeout(WAIT).unwrap();
    }
    service
        .submit(save_with_ticket(&dir.path().join("wrong.txt"), "denied", 7))
        .unwrap();
    assert_eq!(
        receipts.recv_timeout(WAIT).unwrap(),
        (Some(7), SaveEvent::Started)
    );
    assert_eq!(
        receipts.recv_timeout(WAIT).unwrap(),
        (Some(7), SaveEvent::Failed { closed: false })
    );
    for ticket in 0..CAPACITY as i64 {
        service
            .submit(save_with_ticket(&file, "skipped", ticket + 10))
            .unwrap();
    }
    let refused = service
        .submit(save_with_ticket(&file, "refused", 99))
        .unwrap_err();
    assert_eq!(refused.get("ticket"), Some(&Data::Integer(99)));
    drop(service);
    for ticket in 0..CAPACITY as i64 {
        assert_eq!(
            receipts.recv_timeout(WAIT).unwrap(),
            (Some(ticket + 10), SaveEvent::Canceled)
        );
    }
    assert_eq!(
        receipts.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(fs::read_to_string(file).unwrap(), "initial");
}

#[test]
fn full_queue_refuses_at_once_and_close_cancels_queued_writes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    fs::write(&file, "initial").unwrap();
    let (signal, wakes) = mpsc::channel();
    let (resume, paused) = mpsc::channel();
    let service = SourceFiles::new(
        vec![dir.path().into()],
        |_| None,
        move || {
            signal.send(()).unwrap();
            paused.recv_timeout(WAIT).unwrap();
        },
    )
    .unwrap();
    service.submit(read(&file, 0)).unwrap();
    wakes.recv_timeout(WAIT).unwrap();
    for _ in 0..CAPACITY {
        service.submit(save(&file, "cancelled")).unwrap();
    }
    let refused = service.submit(read(&file, 99)).unwrap_err();
    assert_eq!(refused.get("ticket"), Some(&Data::Integer(99)));
    assert_eq!(refused.get("ok"), Some(&Data::Bool(false)));
    drop(service);
    resume.send(()).unwrap();
    assert_eq!(
        wakes.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(fs::read_to_string(file).unwrap(), "initial");
}

#[test]
fn shipped_sources_use_the_overlay_and_cannot_target_other_user_files() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("bundle");
    let folder = dir.path().join("user");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(&bundle).unwrap();
    let file = bundle.join("main.luau");
    fs::write(&file, "shipped").unwrap();
    let installed = Installed {
        bundle: bundle.clone(),
        files: bundle.clone(),
        folder: folder.clone(),
        check: String::new(),
        skill: None,
    };
    let roots = [bundle];
    let run = |request| {
        execute(
            &roots,
            |_| Some("main.luau".into()),
            &request,
            Some(&installed),
        )
    };
    assert_eq!(
        run(read(&file, 1)).unwrap().get("text"),
        Some(&Data::from("shipped"))
    );
    run(save(&file, "override")).unwrap();
    assert_eq!(
        run(read(&file, 2)).unwrap().get("text"),
        Some(&Data::from("override"))
    );
    assert_eq!(
        fs::read_to_string(folder.join("main.luau")).unwrap(),
        "override"
    );
    assert!(run(save(&folder.join("other.luau"), "no")).is_err());
    assert!(execute(&roots, |_| None, &save(&file, "no"), Some(&installed)).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "shipped");
}

#[test]
fn bounded_read_refuses_an_oversized_file_without_returning_partial_text() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("large.luau");
    let source = "x".repeat(MAX_SOURCE);
    fs::write(&file, &source).unwrap();
    let request = read(&file, 17);
    let roots = [dir.path().to_owned()];
    let reply = execute(&roots, |_| None, &request, None).unwrap();
    assert_eq!(
        reply.get("text").and_then(Data::as_str),
        Some(source.as_str())
    );
    fs::write(&file, source + "x").unwrap();
    assert!(execute(&roots, |_| None, &request, None).is_err());
}
