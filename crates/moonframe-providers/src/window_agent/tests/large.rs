//! Scrolled production conversation list. See plans/window-large.md.
use {
    crate::window_agent::{EditPermission, WindowAgent},
    moonframe_core::{
        Action, AppLayer, CaptureGrant, Data, ListWindow, Node, Roots, TextOf, Workspace,
    },
    serde_json::json,
    std::{fs, path::Path, sync::Arc, time::Instant},
};

const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: "inbox",
    inputs: &[],
};
const SOURCE: &str = r#"local conversations = use "conversation-list"
local rows = table.create(COUNT)
for i = 1, COUNT do
    rows[i] = {
        id = tostring(i), name = "Contact " .. i, time = "10:36",
        online = i % 3 == 0, unread = if i % 5 == 0 then 2 else nil,
        preview = "Meeting notes for " .. i,
    }
end
rows[COUNT / 2 + 1].draft = true
rows[COUNT / 2 + 1].preview = "Call at two"
return mod {
    init = function(previous) return previous or {} end,
    update = function(state, msg) state.selected = msg.select end,
    view = function(state)
        return conversations {
            list_id = "threads", action = "inbox.open",
            conversations = rows, selected = state.selected,
        }
    end,
}"#;

struct Case {
    count: usize,
    window: ListWindow,
    source: String,
}

impl Case {
    fn open(&self, path: &Path) -> Workspace {
        let roots = Roots::hosted(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
            AppLayer {
                path: path.into(),
                keep: vec![],
            },
            [],
            None,
        );
        let mut ws =
            Workspace::open_for_window(roots, false, None, [("messaging".to_owned(), true)].into());
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        assert!(ws.set_list_window(GRANT.owner, "threads", self.window));
        ws
    }

    fn rows<'a>(&self, ws: &'a Workspace) -> &'a [Node] {
        let Some(Node::List(list)) = ws.slot(GRANT.owner).unwrap().view() else {
            panic!("missing list: {:?}", ws.problems());
        };
        assert_eq!(list.count, self.count);
        assert_eq!(list.start, self.window.start);
        assert_eq!(list.rows.len(), self.window.len);
        &list.rows
    }

    fn select(&self, ws: &mut Workspace, index: usize) -> u128 {
        let Node::Stack(row) = &self.rows(ws)[index] else {
            panic!("missing row")
        };
        assert!(!row.selected);
        let Some(Action::Send { to: None, msg }) = row.action.clone() else {
            panic!("missing select")
        };
        let id = (self.window.start + index + 1).to_string();
        assert_eq!(msg.get("select"), Some(&Data::from(id)));
        let start = Instant::now();
        ws.send(GRANT.owner, GRANT.owner, msg);
        let elapsed = start.elapsed().as_nanos();
        self.check(ws, index, false);
        elapsed
    }

    fn check(&self, ws: &Workspace, index: usize, edited: bool) {
        for (i, node) in self.rows(ws).iter().enumerate() {
            let Node::Stack(row) = node else {
                panic!("missing row")
            };
            assert_eq!(row.selected, i == index);
        }
        let text = ws.drawn_text(&TextOf::Mod(GRANT.owner.into())).unwrap();
        assert_eq!(text.contains("Call at two"), !edited);
        assert_eq!(text.contains("Unsent message"), edited);
    }

    fn edit(&self, ws: &mut Workspace, index: usize) -> [u128; 4] {
        let (agent, client) = WindowAgent::new(GRANT);
        let mut agent = agent.with_edit(
            &self.source,
            self.source.replace("Call at two", "Unsent message"),
            EditPermission::ApplyAndUndo,
        );
        agent.install(ws, Arc::new(|| {}));
        let capture = ws.component_revision(GRANT.owner, GRANT).unwrap();
        let start = Instant::now();
        ws.finish_capture_pick(|_| Some(GRANT.owner.into()));
        let pick = start.elapsed().as_nanos();
        let mut request = |ws: &mut Workspace, input, redraw| {
            let rx = client.submit(input).unwrap();
            let start = Instant::now();
            let changed = agent.drain_live(ws);
            let elapsed = start.elapsed().as_nanos();
            let reply = rx.try_recv().unwrap();
            assert!(reply.get("error").is_none(), "{reply}");
            assert_eq!(changed, redraw, "{reply}");
            (reply, elapsed)
        };
        let (status, _) = request(ws, json!({"method":"status"}), false);
        assert_eq!(status["state"], "ready");
        assert_eq!(status["revision"], capture);
        assert_eq!(status["current"], true);
        let mut revision = capture.clone();
        let mut operation = |op: &str, key: &str| {
            let preview = op == "preview";
            let (reply, elapsed) = request(ws, json!({"method":op,"revision":revision}), !preview);
            assert_eq!(reply[key], true, "{reply}");
            assert_ne!(reply["revision"], revision);
            assert_ne!(reply["revision"], capture);
            revision = reply["revision"].as_str().unwrap().to_owned();
            if preview {
                assert_eq!(reply["changed_texts"], 1);
            }
            let live = ws.component_revision(GRANT.owner, GRANT).unwrap();
            let expected = if preview {
                &capture
            } else {
                &revision
            };
            assert_eq!(&live, expected);
            let (verdict, _) = request(ws, json!({"method":"verify","revision":capture}), false);
            assert_eq!(verdict["revision"], capture);
            assert_eq!(verdict["current"], preview);
            assert_eq!(verdict["matches"], op != "apply");
            self.check(ws, index, op == "apply");
            elapsed
        };
        let preview = operation("preview", "previewed");
        let apply = operation("apply", "applied");
        let undo = operation("undo", "undone");
        assert!(!agent.close(ws));
        [pick, preview, apply, undo]
    }
}

fn fixture(count: usize, built: usize, source: &str) -> (Case, tempfile::TempDir) {
    let case = Case {
        count,
        window: ListWindow {
            start: count / 2 - built / 2,
            len: built,
        },
        source: source.replace("COUNT", &count.to_string()),
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::create_dir_all(path.join("mods/inbox")).unwrap();
    fs::write(path.join("mods/inbox/main.luau"), &case.source).unwrap();
    fs::write(
        path.join("main.luau"),
        r#"return mod { view = function() return ui.mount "inbox" end }"#,
    )
    .unwrap();
    (case, dir)
}

fn pairs(count: usize, built: usize, warmup: usize, samples: usize) {
    let (case, dir) = fixture(count, built, SOURCE);
    let path = dir.path();
    let mut plain = case.open(path);
    let mut live = case.open(path);
    for i in 0..warmup + samples {
        let index = built / 2 + i % 2;
        let mut baseline = || case.select(&mut plain, index);
        let mut treatment = || (case.select(&mut live, index), case.edit(&mut live, index));
        // Balance run order for each of the two selection targets.
        let (input, (active, [pick, preview, apply, undo])) = if i % 4 < 2 {
            (baseline(), treatment())
        } else {
            let result = treatment();
            (baseline(), result)
        };
        if i >= warmup {
            let pair = i - warmup;
            let combined = active + preview;
            let total = combined + pick + apply + undo;
            println!(
                "large,{count},{built},{pair},{input},{active},{pick},{preview},{apply},{undo},{combined},{total}"
            );
        }
    }
}

#[test]
fn scrolled_selection_survives_edit() {
    pairs(128, 16, 2, 0);
}

#[test]
#[ignore = "release timings, see plans/window-large.md"]
fn preview_under_input() {
    println!(
        "\ncase,rows,built,pair,baseline_ns,input_ns,pick_ns,preview_ns,apply_ns,undo_ns,input_preview_ns,total_ns"
    );
    for (count, built) in [
        (128, 16),
        (1000, 16),
        (10000, 16),
        (1000, 128),
        (10000, 128),
    ] {
        pairs(count, built, 4, 64);
    }
}

// The list already requests only its active window. Avoid constructing
// every input record in each fresh VM when the data is indexable.
const INDEXED: &str = r#"local conversations = use "conversation-list"
local rows = setmetatable({}, {
    __len = function() return COUNT end,
    __index = function(_, i)
        assert(i >= 1 and i <= COUNT)
        local draft = i == COUNT / 2 + 1
        return {
            id = tostring(i), name = "Contact " .. i, time = "10:36",
            online = i % 3 == 0, unread = if i % 5 == 0 then 2 else nil,
            draft = draft, preview = if draft then "Call at two" else "Meeting notes for " .. i,
        }
    end,
})
"#;

fn compare_sources(built: usize, warmup: usize, samples: usize) {
    let count = 10000;
    let indexed = format!(
        "{INDEXED}return mod {}",
        SOURCE.split_once("return mod ").unwrap().1
    );
    let (eager, eager_dir) = fixture(count, built, SOURCE);
    let (lazy, lazy_dir) = fixture(count, built, &indexed);
    let mut a = eager.open(eager_dir.path());
    let mut b = lazy.open(lazy_dir.path());
    assert_eq!(eager.rows(&a), lazy.rows(&b));
    for i in 0..warmup + samples {
        let index = built / 2 + i % 2;
        let mut run_a = || (eager.select(&mut a, index), eager.edit(&mut a, index));
        let mut run_b = || (lazy.select(&mut b, index), lazy.edit(&mut b, index));
        let (first, second) = if i % 4 < 2 {
            (run_a(), run_b())
        } else {
            let second = run_b();
            (run_a(), second)
        };
        assert_eq!(eager.rows(&a), lazy.rows(&b));
        if i >= warmup {
            for (source, (input, [pick, preview, apply, undo])) in
                [("eager", first), ("indexed", second)]
            {
                let pair = i - warmup;
                let combined = input + preview;
                println!(
                    "source,{source},{count},{built},{pair},{input},{pick},{preview},{apply},{undo},{combined}"
                );
            }
        }
    }
}

#[test]
fn indexed_source_matches_eager_rows() {
    compare_sources(16, 2, 0);
}

#[test]
#[ignore = "release timings, see plans/window-indexed.md"]
fn paired_indexed_source_cost() {
    println!(
        "\ncase,source,rows,built,pair,input_ns,pick_ns,preview_ns,apply_ns,undo_ns,input_preview_ns"
    );
    for built in [16, 128] {
        compare_sources(built, 4, 64);
    }
}

// Pair both preview paths on one frozen draw. Only this headless driver waits
// for a reply. A window would return to its event loop and wake on completion.
fn compare_worker(built: usize, warmup: usize, samples: usize) {
    use std::{sync::mpsc, thread};

    let count = 10000;
    let indexed = format!(
        "{INDEXED}return mod {}",
        SOURCE.split_once("return mod ").unwrap().1
    );
    let (case, dir) = fixture(count, built, &indexed);
    let mut ws = case.open(dir.path());
    let before = &case.source;
    let after = before.replace("Call at two", "Unsent message");
    let (submit, jobs) = mpsc::sync_channel::<moonframe_core::ReplayJob>(1);
    let (reply, ready) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        while let Ok(job) = jobs.recv() {
            let start = Instant::now();
            let replay = job.run().unwrap();
            reply.send((replay, start.elapsed().as_nanos())).unwrap();
        }
    });

    for i in 0..warmup + samples {
        let index = built / 2 + i % 2;
        let input = case.select(&mut ws, index);
        let revision = ws.component_revision(GRANT.owner, GRANT).unwrap();
        let start = Instant::now();
        let cap = ws.capture_component(GRANT.owner, &revision, GRANT).unwrap();
        let capture = start.elapsed().as_nanos();
        let direct = || {
            let start = Instant::now();
            let preview = cap.preview_edit(&ws, GRANT, before, &after).unwrap();
            (preview, start.elapsed().as_nanos())
        };
        let split = || {
            let start = Instant::now();
            let job = cap.prepare_edit_replay(&ws, GRANT).unwrap();
            assert!(submit.try_send(job).is_ok());
            let submit = start.elapsed().as_nanos();
            let (replay, run) = ready.recv().unwrap();
            let stage_start = Instant::now();
            let preview = replay
                .preview_edit(&cap, &ws, GRANT, before, &after)
                .unwrap();
            let stage = stage_start.elapsed().as_nanos();
            (preview, submit, run, stage, start.elapsed().as_nanos())
        };
        let direct_first = i % 4 < 2;
        let ((control, sync), (mut preview, submit, run, stage, wall)) = if direct_first {
            (direct(), split())
        } else {
            let result = split();
            (direct(), result)
        };
        assert_eq!(control.view(), preview.view());
        assert_eq!(preview.changed_texts(), 1);
        assert!(cap.matches_live(&ws, GRANT).unwrap());
        let mut undo = preview.apply(&mut ws, GRANT).unwrap();
        case.check(&ws, index, true);
        undo.undo(&mut ws, GRANT).unwrap();
        case.check(&ws, index, false);
        assert!(cap.matches_live(&ws, GRANT).unwrap());
        if i >= warmup {
            let pair = i - warmup;
            let host = submit + stage;
            println!(
                "worker,{count},{built},{pair},{direct_first},{input},{capture},{sync},{submit},{run},{stage},{host},{wall}"
            );
        }
    }
    drop(submit);
    worker.join().unwrap();
}

#[test]
fn worker_preview_matches_direct_scrolled_rows() {
    compare_worker(16, 4, 0);
}

#[test]
#[ignore = "release timings, see plans/window-worker.md"]
fn paired_worker_cost() {
    println!(
        "\ncase,rows,built,pair,direct_first,input_ns,capture_ns,sync_ns,submit_ns,replay_ns,stage_ns,host_ns,wall_ns"
    );
    for built in [16, 128] {
        compare_worker(built, 4, 64);
    }
}
