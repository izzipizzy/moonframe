//! Paired release probe for the actual DevTools editor. Only this headless
//! harness waits for the worker. A window handles the reply on another wake.
use {
    crate::{
        ActionPermission, ActionScope, CaptureGrant, DEVTOOLS, Data, Input, ReplayJob, Workspace,
        view_access::tests::save::{ORIGINAL, open_project, target},
    },
    std::{fs, sync::mpsc, thread, time::Instant},
};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: DEVTOOLS,
    inputs: &[],
};
const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};
const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../app/mods/devtools/main.luau"
));

fn elapsed<T>(work: impl FnOnce() -> T) -> (T, u128) {
    let start = Instant::now();
    let result = work();
    (result, start.elapsed().as_nanos())
}

fn edit(ws: &mut Workspace, draft: &str) -> u128 {
    let message = Input::message(&Data::from("edit"), draft);
    elapsed(|| ws.send(DEVTOOLS, DEVTOOLS, message)).1
}

fn measure(bytes: usize, samples: usize) {
    let original = format!("{ORIGINAL}\n--{}", "x".repeat(bytes - ORIGINAL.len() - 3));
    let draft = format!("{original}a");
    let newer = format!("{draft}b");
    let after = SOURCE.replace(
        "saves, and the window reloads",
        "saves and reloads this window",
    );
    let base = tempfile::tempdir().unwrap();
    let current = tempfile::tempdir().unwrap();
    // Isolate the old editor binding in a private layer. Both runs still
    // use the same component library and file contents.
    let path = base.path().join("mods/devtools");
    fs::create_dir_all(&path).unwrap();
    let old = SOURCE.replace(r#"value = file.text or """#, "value = file.loaded");
    assert_ne!(old, SOURCE);
    fs::write(path.join("main.luau"), &old).unwrap();
    let mut control = open_project(base.path(), &original);
    let mut ws = open_project(current.path(), &original);
    assert_eq!(
        control.slot(DEVTOOLS).unwrap().source().unwrap(),
        path.join("main.luau")
    );
    let (submit, jobs) = mpsc::sync_channel::<ReplayJob>(1);
    let (reply, results) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        while let Ok(job) = jobs.recv() {
            reply.send(elapsed(|| job.run().unwrap())).unwrap();
        }
    });

    for i in 0..samples + 4 {
        let old_first = i % 2 == 0;
        let (old_ns, edit_ns) = if old_first {
            (edit(&mut control, &draft), edit(&mut ws, &draft))
        } else {
            let input = edit(&mut ws, &draft);
            (edit(&mut control, &draft), input)
        };
        let action = target();
        let (snapshot, query) = elapsed(|| ws.query_action(DEVTOOLS, READ, &action).unwrap());
        assert!(!snapshot.item.disabled);
        let (report, explain) = elapsed(|| ws.explain_row(DEVTOOLS, &action, false).unwrap());
        assert_eq!(
            report
                .get("declared")
                .unwrap()
                .get("action")
                .unwrap()
                .get("reason"),
            Some(&Data::from("dirty"))
        );
        let (capture, freeze) = elapsed(|| {
            ws.capture_component(DEVTOOLS, &snapshot.revision, GRANT)
                .unwrap()
        });
        let direct = || elapsed(|| capture.preview_edit(&ws, GRANT, SOURCE, &after).unwrap());
        let split = || {
            let start = Instant::now();
            let job = capture.prepare_edit_replay(&ws, GRANT).unwrap();
            assert!(submit.try_send(job).is_ok());
            let prepare = start.elapsed().as_nanos();
            let (result, replay) = results.recv().unwrap();
            let (preview, stage) = elapsed(|| {
                result
                    .preview_edit(&capture, &ws, GRANT, SOURCE, &after)
                    .unwrap()
            });
            (preview, prepare, replay, stage, start.elapsed().as_nanos())
        };
        let direct_first = i % 4 < 2;
        let ((baseline, sync), (mut preview, prepare, replay, stage, wall)) = if direct_first {
            (direct(), split())
        } else {
            let result = split();
            (direct(), result)
        };
        assert_eq!(baseline.view(), preview.view());
        assert_eq!(preview.changed_texts(), 1);
        let (undo, apply) = elapsed(|| preview.apply(&mut ws, GRANT).unwrap());
        edit(&mut ws, &newer);
        let (mut recovery, restore) = elapsed(|| undo.preview_recovery(&ws, GRANT).unwrap());
        let (_, recover) = elapsed(|| recovery.apply(&mut ws, GRANT).unwrap());
        let state = ws.slot(DEVTOOLS).unwrap().state().unwrap().unwrap();
        assert_eq!(
            state.get("source").unwrap().get("text"),
            Some(&Data::from(newer.as_str()))
        );
        assert!(ws.take_requests().is_empty());
        edit(&mut control, &original);
        edit(&mut ws, &original);
        if i >= 4 {
            let pair = i - 4;
            println!(
                "save,{bytes},{pair},{old_first},{direct_first},{old_ns},{edit_ns},{query},{explain},{freeze},{sync},{prepare},{replay},{stage},{wall},{apply},{restore},{recover}"
            );
        }
    }
    drop(submit);
    worker.join().unwrap();
}

#[test]
#[ignore = "release timings, see plans/save-action.md"]
fn paired_save_cost() {
    println!(
        "case,bytes,pair,old_first,direct_first,old_ns,edit_ns,query_ns,explain_ns,capture_ns,sync_ns,submit_ns,replay_ns,stage_ns,wall_ns,apply_ns,recovery_preview_ns,recover_ns"
    );
    for bytes in [1024, 65536] {
        measure(bytes, 64);
    }
}
