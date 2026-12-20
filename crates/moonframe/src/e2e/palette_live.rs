// Disposable Tally project for both real renderer test windows.
use {
    moonframe_core::{
        ActionPermission, CaptureGrant, Data, Node, SHELL, SemanticAction, Workspace,
    },
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            AgentClient, SiteMode, WindowAgent,
            proposal::site::{SiteEdit, SiteField, SiteGrant, SiteUndo},
        },
    },
    serde_json::{Value, json},
    std::{
        fs,
        io::{self, Write},
        path::Path,
        sync::mpsc::{self, Receiver},
        thread,
        time::{Duration, Instant},
    },
    tempfile::TempDir,
};

pub const NAME: &str = "meeting-submit";
pub const OWNER: &str = "meetings/meeting-submit#toolbar";
pub const FILE: &str = "components/meeting-submit.luau";
const LINE: &str = r#"ui.text "Schedule","#;

pub fn project() -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let app = repo.join("examples/pipeline");
    for file in ["main.luau", "style.luau"] {
        fs::copy(app.join(file), root.join(file)).unwrap();
    }
    fs::create_dir(root.join("components")).unwrap();
    for part in [
        "week-calendar",
        "dropdown",
        "chips",
        "avatar",
        "icon-button",
        "kbd",
        "table",
        "segmented",
        "menu",
        "breadcrumbs",
    ] {
        let file = format!("components/{part}.luau");
        fs::copy(repo.join("app").join(&file), root.join(file)).unwrap();
    }
    for name in ["topbar", "sidebar", "feedback", "meetings"] {
        let file = format!("mods/{name}/main.luau");
        fs::create_dir_all(root.join("mods").join(name)).unwrap();
        let from = if name == "feedback" {
            repo.join("app")
        } else {
            app.clone()
        };
        fs::copy(from.join(&file), root.join(file)).unwrap();
    }
    // The button is inline in the bundled app. Extract its existing row and
    // forward its click back to the same mod, with a stable semantic target.
    let file = root.join("mods/meetings/main.luau");
    let page = fs::read_to_string(&file).unwrap();
    let (before, end) = page.split_once(LINE).unwrap();
    let index = before.rfind("ui.row {").unwrap();
    let end = end.strip_prefix("\n\t\t\t\t},").unwrap();
    let row = format!("{}{LINE}\n}}", &before[index..]);
    let source = format!(
        r#"return component {{
    init = function(previous) return previous or {{}} end,
    update = function(state, msg)
        if msg == "schedule" then return state, {{ {{ to = "parent", msg = msg }} }} end
    end,
    build = function()
        return {}
    end,
}}"#,
        row.replace(
            r#"msg = "schedule","#,
            r#"msg = "schedule", semantic = { action = "meeting.submit", id = "create" },"#
        )
    );
    fs::write(root.join(FILE), &source).unwrap();
    fs::write(
        file,
        format!(
            "local submit = use \"{NAME}\"\n{}submit {{ id = \"toolbar\" }},{end}",
            &before[..index]
        ),
    )
    .unwrap();
    (dir, source)
}

pub fn start(ws: &mut Workspace) {
    let date = "2026-12-16";
    ws.set_host(
        "meetings",
        Data::map([
            ("today", date.into()),
            ("me", "owner".into()),
            ("meetings", Data::List(Vec::new())),
            (
                "now",
                Data::map([("date", date.into()), ("hour", Data::Integer(8))]),
            ),
        ]),
    );
    ws.send(SHELL, "sidebar", Data::map([("select", "meetings".into())]));
    search(ws, "draft");
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert!(ws.slot(OWNER).is_some(), "no schedule instance");
}

pub fn search(ws: &mut Workspace, value: &str) {
    ws.send(
        SHELL,
        "meetings",
        Data::map([("msg", "query".into()), ("value", value.into())]),
    );
}

pub fn check(ws: &Workspace, query: &str) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let state = ws.slot("meetings").unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("query").and_then(Data::as_str), Some(query));
    fn search_value(node: &Node) -> Option<&str> {
        match node {
            Node::Input(input) if input.id.as_deref() == Some("search") => input.value.as_deref(),
            Node::Stack(stack) => stack.children.iter().find_map(search_value),
            _ => None,
        }
    }
    assert_eq!(
        ws.slot("meetings").unwrap().view().and_then(search_value),
        Some(query)
    );
}

const TARGET: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &[],
};
const PEERS: &[CaptureGrant<'static>] = &[TARGET, CaptureGrant {
    owner: "meetings",
    inputs: &["meetings"],
}];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Refuse,
    Apply,
    Undo,
}
impl Phase {
    pub fn query(self) -> &'static str {
        if self == Self::Undo {
            "newer draft"
        } else {
            "draft"
        }
    }

    pub fn before(self) -> &'static str {
        if self == Self::Undo {
            "Schedule later"
        } else {
            "Schedule"
        }
    }

    pub fn after(self) -> &'static str {
        if self == Self::Apply {
            "Schedule later"
        } else {
            "Schedule"
        }
    }
}

pub fn arm(source: &str, undo: Option<SiteUndo>) -> (WindowAgent, AgentClient, Receiver<SiteEdit>) {
    let mode = match undo {
        Some(record) => SiteMode::Undo(record),
        None => SiteMode::Apply(
            SiteGrant::new(
                NAME,
                source,
                SemanticAction {
                    action: "meeting.submit".into(),
                    id: "create".into(),
                },
                "toolbar_caption",
                SiteField::Label,
                LINE,
                &[("c1", "Create meeting"), ("c9", "Schedule later")],
            )
            .unwrap()
            .with_public_intents(&[
                ("c1", "Describe creating a meeting"),
                ("c9", "Describe submission for a later time"),
            ])
            .unwrap(),
        ),
    };
    let (agent, client) = WindowAgent::new(TARGET);
    let (agent, queue) = agent
        .with_actions(ActionPermission::Read)
        .with_inspection()
        .with_site_proposals(mode);
    (agent, client, queue)
}

// This external test clock advances a test window between nonblocking checks.
// No workspace borrow or UI callback spans a wait.
fn turns<W, T>(
    w: &mut W,
    tick: &mut impl FnMut(&mut W),
    mut check: impl FnMut(&mut W) -> Option<T>,
) -> (T, usize) {
    let deadline = Instant::now() + Duration::from_secs(12);
    for n in 1.. {
        tick(w);
        if let Some(result) = check(w) {
            return (result, n);
        }
        assert!(Instant::now() < deadline, "review completion timeout");
        thread::sleep(Duration::from_millis(2));
    }
    unreachable!()
}

fn exchange<W>(w: &mut W, ask: &mut impl FnMut(&mut W, Value) -> Value) -> Option<Value> {
    let mut input = String::new();
    assert!(io::stdin().read_line(&mut input).unwrap() > 0);
    if input.trim() == "end" {
        return None;
    }
    let request: Value = serde_json::from_str(&input).unwrap();
    let reply = ask(w, request);
    for text in [
        "Schedule",
        "Create meeting",
        "draft",
        "2026-12-16",
        ".luau",
        "ui.text",
    ] {
        assert!(!reply.to_string().contains(text));
    }
    println!("live-reply {reply}");
    io::stdout().flush().unwrap();
    Some(reply)
}

pub struct Review<'a> {
    pub phase: Phase,
    pub root: &'a Path,
    pub source: &'a str,
    pub queue: Receiver<SiteEdit>,
}

impl Review<'_> {
    pub fn run<W: ReviewWindow>(
        &self,
        w: &mut W,
        mut ask: impl FnMut(&mut W, Value) -> Value,
        mut tick: impl FnMut(&mut W),
        mut reloaded: impl FnMut(&mut W) -> bool,
        mut observe: impl FnMut(&mut W, &str) -> Value,
    ) -> Option<SiteUndo> {
        let phase = self.phase;
        let original = self.source;
        let file = self.root.join(FILE);
        let before = observe(w, phase.before());
        w.read_review(|ws| check(ws, phase.query()));
        let mut requests = 0;
        loop {
            requests += 1;
            assert!(requests <= 8);
            let reply = exchange(w, &mut ask).unwrap();
            if reply["proposed"] == true {
                break;
            }
            assert!(reply.get("error").is_none(), "{reply}");
        }
        let edit = self.queue.try_recv().unwrap();
        let start = Instant::now();
        let captured = w.read_review(|ws| edit.capture(ws, PEERS).unwrap());
        let (pending, job) = w.read_review(|ws| captured.prepare(ws).unwrap());
        let capture_us = start.elapsed().as_micros();
        let (tx, rx) = mpsc::sync_channel(1);
        let (release, gate) = mpsc::sync_channel::<()>(1);
        let path = file.clone();
        let root = self.root.to_owned();
        thread::spawn(move || {
            gate.recv_timeout(Duration::from_secs(10)).unwrap();
            let time = Instant::now();
            let checked = job.run();
            let elapsed = time.elapsed();
            let disk = fs::read_to_string(path).unwrap();
            tx.send((checked, elapsed, disk, root.canonicalize().unwrap()))
                .unwrap();
        });
        tick(w);
        let probe = exchange(w, &mut ask).unwrap();
        assert_eq!(probe["state"], "queued");
        assert!(probe.get("confirmation").is_none());
        let _ = observe(w, phase.before());
        release.send(()).unwrap();
        let ((checked, replay, disk, root), worker_turns) =
            turns(w, &mut tick, |_| rx.try_recv().ok());
        let preview = pending.finish(checked.unwrap()).unwrap();
        assert_eq!(edit.before(), disk);
        let candidate = if phase == Phase::Undo {
            original.to_owned()
        } else {
            original.replace(LINE, r#"ui.text "Schedule later","#)
        };
        assert_eq!(edit.after(), candidate);
        let mut undo = None;
        let mut publish_turns = 0;
        let mut reload_turns = 0;
        let mut approval_us = 0;
        let after = if phase == Phase::Refuse {
            drop(preview);
            drop(edit);
            observe(w, phase.before())
        } else {
            let time = Instant::now();
            let (patch, next) = w.read_review(|ws| preview.approve(ws, &disk).unwrap());
            approval_us = time.elapsed().as_micros();
            let published =
                commit_reviewed(root, "component:meeting-submit", patch, || {}).unwrap();
            let (written, count) = turns(w, &mut tick, |_| published.try_recv().ok());
            written.unwrap();
            publish_turns = count;
            let report = edit.written().unwrap();
            undo = next;
            let (_, count) = turns(w, &mut tick, |w| reloaded(w).then_some(()));
            reload_turns = count;
            let loaded = w.read_review(|ws| report.loaded(ws, PEERS).unwrap());
            let observed = observe(w, phase.after());
            loaded.drawn();
            observed
        };
        let elapsed = start.elapsed();
        w.read_review(|ws| check(ws, phase.query()));
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            original.replace("Schedule\"", &format!("{}\"", phase.after()))
        );
        let receipt = exchange(w, &mut ask).unwrap();
        if phase == Phase::Refuse {
            assert_eq!(receipt["state"], "denied");
            assert!(receipt.get("confirmation").is_none());
        } else {
            assert_eq!(receipt["state"], "loaded");
            assert_eq!(receipt["draw"], "observed");
            assert_eq!(receipt["presentation"], "unsupported");
            let query = exchange(w, &mut ask).unwrap();
            assert_eq!(query["revision"], receipt["loaded_revision"]);
        }
        assert!(exchange(w, &mut ask).is_none());
        println!(
            "live-measure {}",
            json!({"phase":format!("{phase:?}"),"snapshot_us":capture_us,"replay_us":replay.as_micros(),"approval_us":approval_us,"through_check_us":elapsed.as_micros(),"worker_turns":worker_turns,"publish_turns":publish_turns,"reload_turns":reload_turns,"before":before,"after":after,"query_bytes":phase.query().len()})
        );
        undo
    }
}
