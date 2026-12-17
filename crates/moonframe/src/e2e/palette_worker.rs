// Included alongside the unchanged mounted review fixture in both test hosts.
use {
    moonframe_core::CaptureError,
    std::{sync::mpsc, thread},
};

pub const STEPS: [(Phase, bool); 4] = [
    (Phase::Refuse, true),
    (Phase::Refuse, false),
    (Phase::Apply, false),
    (Phase::Undo, false),
];

pub fn open(ws: &mut Workspace) {
    ws.send(SHELL, "palette", "open".into());
    assert_open(ws);
}

pub fn assert_open(ws: &Workspace) {
    assert_eq!(
        ws.slot("palette")
            .unwrap()
            .state()
            .unwrap()
            .unwrap()
            .get("open"),
        Some(&Data::from(true))
    );
}

fn normalize(node: &mut Node, from: &str, to: &str) -> usize {
    match node {
        Node::Overlay(layer) => normalize(&mut layer.content, from, to),
        Node::Stack(stack) => stack
            .children
            .iter_mut()
            .map(|c| normalize(c, from, to))
            .sum(),
        Node::Text(t) if t.text == from => {
            t.text = to.into();
            1
        },
        _ => 0,
    }
}

pub fn worker<W: ReviewWindow>(
    w: &mut W,
    root: &Path,
    step: (Phase, bool),
    picked: ComponentCapture,
    type_x: impl FnOnce(&mut W),
) -> bool {
    let (phase, stale) = step;
    let query = if stale {
        "zzq"
    } else {
        phase.query()
    };
    let candidate_label = if phase == Phase::Undo {
        OLD
    } else {
        NEW
    };
    assert!(picked.is_component_instance() && picked.picked_action().is_none());
    assert_eq!(picked.owner(), OWNER);
    let literal = format!("\"{OLD}\"");
    assert_eq!(SOURCE.matches(&literal).count(), 1);
    let updated = SOURCE.replace(&literal, &format!("\"{NEW}\""));
    let (before, after) = if phase == Phase::Undo {
        (updated.as_str(), SOURCE)
    } else {
        (SOURCE, updated.as_str())
    };
    let file = root.join(FILE);
    let initial = w.read_review(|ws| {
        assert_open(ws);
        check_tree(
            ws.slot(OWNER).unwrap().view().unwrap(),
            query,
            phase.before(),
        );
        ws.component_revision(OWNER, CHILD).unwrap()
    });
    assert_eq!(initial, picked.revision());
    let start = Instant::now();
    let parent = w.read_review(|ws| {
        let revision = ws.component_revision("palette", PARENT).unwrap();
        ws.capture_component("palette", &revision, PARENT).unwrap()
    });
    let (pending, job) = w.read_review(|ws| {
        ComponentReview::new(NAME, before, after)
            .unwrap()
            .prepare(ws, &[(&parent, PARENT), (&picked, CHILD)])
            .unwrap()
    });
    let snapshot_us = start.elapsed().as_micros();

    // Only the test driver coordinates the race. No live workspace borrow
    // survives dispatch. The stale trial keeps completion pending through input.
    let (post, done) = mpsc::sync_channel(1);
    let (started, running) = mpsc::sync_channel(1);
    let (release, hold) = mpsc::sync_channel(1);
    let test_thread = thread::current().id();
    let disk = file.clone();
    thread::spawn(move || {
        assert_ne!(thread::current().id(), test_thread);
        let begin = Instant::now();
        if stale {
            started.send(()).unwrap();
        }
        let checked = job.run_checked(|index, mut old, new| {
            if index == 1 {
                check_tree(&old, query, phase.before());
                check_tree(new, query, candidate_label);
                assert_eq!(normalize(&mut old, phase.before(), candidate_label), 1);
            }
            if &old != new {
                return Err(CaptureError::Unsupported);
            }
            Ok(())
        });
        let end = Instant::now();
        if stale {
            hold.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        let current = fs::read_to_string(disk).unwrap();
        post.send((checked, current, begin, end)).unwrap();
    });
    let input = if stale {
        running.recv_timeout(Duration::from_secs(5)).unwrap();
        let input = Instant::now();
        type_x(w);
        w.read_review(|ws| {
            assert_open(ws);
            check(ws, phase, OLD);
            assert_ne!(ws.component_revision(OWNER, CHILD).unwrap(), initial);
        });
        let settled = Instant::now();
        assert!(matches!(done.try_recv(), Err(mpsc::TryRecvError::Empty)));
        release.send(()).unwrap();
        Some((input, settled))
    } else {
        None
    };
    let (checked, current, begin, end) = done.recv_timeout(Duration::from_secs(5)).unwrap();
    let preview = pending.finish(checked.unwrap()).unwrap();
    assert_eq!(current, before);
    assert!(preview.view(OWNER).is_some());
    let recheck = Instant::now();
    let patch = if stale {
        assert!(matches!(
            w.read_review(|ws| preview.approve(ws, &current)),
            Err(CaptureError::Stale)
        ));
        None
    } else if phase == Phase::Refuse {
        drop(preview);
        None
    } else {
        Some(w.read_review(|ws| preview.approve(ws, &current).unwrap()))
    };
    let recheck_us = recheck.elapsed().as_micros();
    let approved = patch.is_some();
    if let Some(patch) = patch {
        assert_eq!(patch.apply_to(before).unwrap(), after);
        let receipt = commit_reviewed(
            root.canonicalize().unwrap(),
            "component:command-palette",
            patch,
            || {},
        )
        .unwrap();
        assert_eq!(
            receipt.recv_timeout(Duration::from_secs(5)).unwrap(),
            Ok(())
        );
    }
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        if approved {
            after
        } else {
            before
        }
    );
    eprintln!(
        "worker_review {}",
        json!({
            "phase":if stale {"Stale".to_owned()} else {format!("{phase:?}")},
            "approved":approved, "revision":picked.revision(), "parent_revision":parent.revision(),
            "query_bytes":query.len(), "snapshot_us":snapshot_us,
            "replay_start_us":begin.duration_since(start).as_micros(),
            "replay_end_us":end.duration_since(start).as_micros(),
            "input_us":input.map(|(a,b)|[a.duration_since(start).as_micros(),b.duration_since(start).as_micros()]),
            "recheck_us":recheck_us,
            "through_disk_us":start.elapsed().as_micros()
        })
    );
    approved
}

pub fn expected(phase: Phase) -> &'static str {
    phase.query()
}
