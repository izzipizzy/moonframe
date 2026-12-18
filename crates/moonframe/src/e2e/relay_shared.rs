//! One real Relay mount, private data and a disposable component edit on both hosts.
use {
    moonframe_core::{CaptureGrant, Data, Node, Workspace},
    moonframe_providers::{
        source_files::commit_reviewed,
        window_agent::{
            AgentClient, client,
            proposal::{
                ApprovedPatch,
                layout::{LayoutGrant, LayoutPick, LayoutSession},
                module::LocalReview,
            },
        },
    },
    serde_json::{Value, json},
    std::{
        fs,
        io::{self, Read, Write},
        os::unix::net::UnixStream,
        path::Path,
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    },
    tempfile::TempDir,
};

pub const WAIT: Duration = Duration::from_secs(5);
pub const FILE: &str = "components/conversation-list.luau";
pub const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: "sidebar",
    inputs: &["relay"],
};
const ORIGINAL: &str = include_str!("../../../../app/components/conversation-list.luau");
const SHELL: &str = r#"return mod {
    view = function()
        return ui.row { grow=true, gap="none",
            ui.column { class="pane", width=WIDTH, shrink=false, ui.mount "sidebar" },
        }
    end,
}"#;

pub fn project(width: u32) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::create_dir_all(root.join("mods/sidebar")).unwrap();
    fs::create_dir_all(root.join("providers/relay")).unwrap();
    fs::write(
        root.join("providers/relay/provider.toml"),
        "kind = 'native'\ninterval = 3600\n",
    )
    .unwrap();
    fs::write(
        root.join("main.luau"),
        SHELL.replace("WIDTH", &width.to_string()),
    )
    .unwrap();
    for file in ["mods/sidebar/main.luau", "style.luau"] {
        fs::copy(repo.join("examples/relay").join(file), root.join(file)).unwrap();
    }
    fs::create_dir(root.join("components")).unwrap();
    for name in [
        "avatar",
        "count-bubble",
        "conversation-list",
        "kbd",
        "pill-tabs",
        "search-field",
    ] {
        let file = format!("components/{name}.luau");
        fs::copy(repo.join("app").join(&file), root.join(file)).unwrap();
    }
    dir
}

pub fn feed(ws: &mut Workspace, query: &str, selected: &str) {
    ws.set_host("relay", data(query, selected));
}

// Exercise the interval between a checked draw changing and the renderer
// repainting it. Neither the recycled position nor the old row may win.
pub fn reorder(ws: &mut Workspace, hit: &moonframe_core::LayoutHit) {
    use moonframe_core::{CaptureError, LayoutHit};
    let (_, row) = hit.resolve(ws, GRANT).unwrap();
    assert!(matches!(row, Node::Stack(s) if !s.selected));
    assert!(matches!(
        hit.resolve(ws, CaptureGrant {
            owner: "shell",
            inputs: &[]
        }),
        Err(CaptureError::Denied)
    ));
    let copy = row.clone();
    let detached = LayoutHit::record(ws, GRANT.owner, &copy).unwrap();
    assert!(matches!(
        detached.resolve(ws, GRANT),
        Err(CaptureError::Missing)
    ));
    let Data::Map(mut next) = data("", "fake") else {
        unreachable!()
    };
    let Some(Data::List(items)) = next.get_mut("conversations") else {
        unreachable!()
    };
    items.reverse();
    ws.set_host("relay", Data::Map(next));
    assert!(matches!(hit.resolve(ws, GRANT), Err(CaptureError::Stale)));
    feed(ws, "", "fake");
    assert!(matches!(hit.resolve(ws, GRANT), Err(CaptureError::Stale)));
}

fn data(query: &str, selected: &str) -> Data {
    let row = |id: &str, name: &str, time: &str, preview: &str, color: &str| {
        Data::map([
            ("id", Data::from(id)),
            ("name", name.into()),
            ("time", time.into()),
            ("preview", preview.into()),
            ("color", color.into()),
        ])
    };
    Data::map([
        (
            "conversations",
            Data::List(vec![
                row("fake", "Example", "9:41", "Hi", "#0000ff"),
                row("b", "Bea", "9:42", "Bye", "#ff0000"),
            ]),
        ),
        ("selected", selected.into()),
        ("filter", "all".into()),
        ("search", query.into()),
    ])
}

pub fn expected(command: &str, key: &str, value: &str) -> (String, String, Data) {
    (
        "relay".into(),
        "sidebar".into(),
        Data::map([("cmd", Data::from(command)), (key, value.into())]),
    )
}

// Fill the private socket before the user journey. Wait for the actual
// response to hit backpressure, then leave it blocked until after idle.
struct Backpressure {
    stream: UnixStream,
    blocked: mpsc::Sender<()>,
}

impl Write for Backpressure {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self.stream.write(data) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                self.stream.set_nonblocking(false)?;
                self.blocked.send(()).unwrap();
                self.stream.write(data)
            },
            result => result,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

pub struct Peer {
    socket: UnixStream,
    padding: usize,
    worker: thread::JoinHandle<io::Result<()>>,
}

impl Peer {
    pub fn start(client: AgentClient, mut pump: impl FnMut()) -> Self {
        let (socket, mut stream) = UnixStream::pair().unwrap();
        socket.set_read_timeout(Some(WAIT)).unwrap();
        stream.set_nonblocking(true).unwrap();
        let mut padding = 0;
        let mut chunk = 8192;
        let zeros = [0; 8192];
        loop {
            match stream.write(&zeros[..chunk]) {
                Ok(n) if n > 0 => padding += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if chunk == 1 {
                        break;
                    }
                    chunk = 1;
                },
                result => panic!("unexpected fill result {result:?}"),
            }
        }
        let (blocked, notice) = mpsc::channel();
        let worker = thread::spawn(move || {
            client.serve(&b"{\"method\":\"status\"}\n"[..], Backpressure {
                stream,
                blocked,
            })
        });
        let deadline = std::time::Instant::now() + WAIT;
        loop {
            pump();
            match notice.recv_timeout(Duration::from_millis(2)) {
                Ok(()) => break,
                Err(mpsc::RecvTimeoutError::Timeout) if std::time::Instant::now() < deadline => {},
                other => panic!("status response did not block: {other:?}"),
            }
        }
        Self {
            socket,
            padding,
            worker,
        }
    }

    pub fn finish(mut self) {
        assert!(!self.worker.is_finished());
        let mut bytes = Vec::new();
        self.socket.read_to_end(&mut bytes).unwrap();
        self.worker.join().unwrap().unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes[self.padding..]).unwrap(),
            json!({"state":"waiting"})
        );
        eprintln!(
            "relay_peer,blocked=true,padding={},status=waiting",
            self.padding
        );
    }
}

fn rows<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    if let Node::Stack(s) = node {
        if s.look.class.iter().any(|c| c == "conversation-list-row") {
            out.push(node);
        }
        for child in &s.children {
            rows(child, out);
        }
    }
}

fn contains(node: &Node, label: &str) -> bool {
    match node {
        Node::Text(t) => t.text == label,
        Node::Stack(s) => s.children.iter().any(|c| contains(c, label)),
        _ => false,
    }
}

// The inert search box is static text, so the list can start higher.
// Require the same name and time boxes relative to the name top edge.
#[derive(Debug, PartialEq)]
pub struct Row {
    name: [f32; 3],
    time: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct Case {
    pub width: u32,
    pub inspect: bool,
}

impl Case {
    fn check(self, node: &Node, edited: bool, filtered: bool, inert: bool) {
        let mut list = vec![];
        rows(node, &mut list);
        assert_eq!(
            list.len(),
            if filtered {
                1
            } else {
                2
            }
        );
        for row in list {
            let Node::Stack(stack) = row else {
                unreachable!()
            };
            assert_eq!(stack.action.is_none(), inert);
            assert!(row.semantic_action().is_none());
            let bea = contains(row, "Bea");
            assert!(contains(
                row,
                if bea {
                    "9:42"
                } else {
                    "9:41"
                }
            ));
            assert_eq!(stack.selected, bea == filtered);
            let layout = row.public_layout().unwrap();
            assert_eq!(
                layout.get("input"),
                Some(&Data::from("measured")),
                "{layout:?}"
            );
            assert_eq!(layout.get("feature"), Some(&Data::from("time_inline")));
            assert_eq!(
                layout.get("width").and_then(Data::as_i64),
                Some(i64::from(self.width))
            );
            assert_eq!(
                layout.get("minimum").and_then(Data::as_i64),
                Some(if edited {
                    280
                } else {
                    0
                })
            );
            assert_eq!(
                layout.get("shown"),
                Some(&Data::Bool(!edited || self.width >= 280))
            );
        }
        assert_eq!(contains(node, "Example"), !filtered);
        assert!(contains(node, "Bea"));
    }

    pub fn live(self, ws: &Workspace, edited: bool, filtered: bool) {
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        self.check(
            ws.slot("sidebar").unwrap().view().unwrap(),
            edited,
            filtered,
            false,
        );
    }

    pub fn observe(
        self,
        host: &str,
        stage: &str,
        name: [f32; 4],
        time: [f32; 4],
        edited: bool,
        draw: u64,
    ) -> Row {
        eprintln!(
            "relay,{host},{},{},{stage},draw={draw},name={name:?},time={time:?}",
            self.width, self.inspect
        );
        for [x, y, w, h] in [name, time] {
            assert!(
                x >= 0.
                    && y >= 0.
                    && w > 0.
                    && h > 0.
                    && x + w <= self.width as f32
                    && y + h <= 600.
            );
        }
        if edited && self.width < 280 {
            assert!(time[1] >= name[1] + name[3] - 1.);
        } else {
            assert!(time[0] >= name[0] + name[2] - 1.);
            assert!((time[1] + time[3] / 2. - name[1] - name[3] / 2.).abs() < 3.);
        }
        Row {
            name: [name[0], name[2], name[3]],
            time: [time[0], time[1] - name[1], time[2], time[3]],
        }
    }
}

// All blocking waits and file reads belong to the test operator, outside
// window callbacks. A fresh live check follows the separate preview draw.
pub trait Host {
    fn read<R>(&mut self, read: impl FnOnce(&Workspace) -> R) -> R;
    fn pick<R>(
        &mut self,
        at: (f32, f32),
        visit: impl FnOnce(&Workspace, &moonframe_core::LayoutHit) -> R,
    ) -> R;
}

// Only the trusted host binds the wording to a local component and allowed
// change. A new client on each visit has the connection and public request.
const INTENT: &str = "Move time below the name under 280 points";

pub fn initial_grant() -> LayoutGrant {
    LayoutGrant::new(
        "conversation-list",
        ORIGINAL,
        "time_inline",
        "TIME_BELOW_MINIMUM",
        0,
        280,
        INTENT,
    )
    .unwrap()
}

struct Visit {
    session: LayoutSession,
    client: AgentClient,
    proposal: client::Proposal,
}

fn exchange<'a>(
    session: &'a mut LayoutSession,
    client: &'a AgentClient,
    ws: &'a Workspace,
) -> impl FnMut(Value) -> Value + 'a {
    move |request| {
        let reply = client.submit(request).unwrap();
        session.drain(ws);
        let public = reply.try_recv().unwrap();
        let raw = public.to_string();
        for private in [
            FILE,
            "TIME_BELOW_MINIMUM",
            "Bea",
            "Example",
            "9:42",
            "fake",
            "9:41",
            "Bye",
        ] {
            assert!(!raw.contains(private), "private field in response: {raw}");
        }
        public
    }
}

pub struct Approved {
    patch: ApprovedPatch,
    visit: Option<Visit>,
}

impl Approved {
    pub fn write(self, root: &Path) -> Written {
        let receipt = commit_reviewed(
            root.canonicalize().unwrap(),
            "component:conversation-list",
            self.patch,
            || {},
        )
        .unwrap();
        assert_eq!(receipt.recv_timeout(WAIT).unwrap(), Ok(()));
        let mut visit = self.visit;
        if let Some(v) = &mut visit {
            v.session.written().unwrap();
        }
        Written(visit)
    }
}

pub struct Written(Option<Visit>);

impl Written {
    pub fn loaded(self, host: &mut impl Host) -> Option<LayoutGrant> {
        let Visit {
            mut session,
            client,
            proposal,
        } = self.0?;
        host.read(|ws| {
            let next = session.loaded(ws).unwrap();
            let outcome = proposal
                .outcome(exchange(&mut session, &client, ws))
                .unwrap();
            assert_eq!(outcome["state"], "loaded");
            assert_eq!(outcome["presentation"], "unsupported");
            next
        })
    }
}

pub fn review(
    host: &mut impl Host,
    case: Case,
    undo: bool,
    grant: Option<LayoutGrant>,
    root: &Path,
    draw: impl FnOnce(Workspace) -> Row,
) -> (Approved, Row) {
    // Script pointer positions in window points. The filtered list has
    // one row left. No labels, keys or provider values enter the hit test.
    let at = if undo {
        (70., 145.)
    } else {
        (70., 210.)
    };
    eprintln!(
        "visible_pick,width={},trace={},undo={undo},point={at:?}",
        case.width, case.inspect
    );
    if case.width >= 280 {
        return control(host, case, undo, grant, root, draw, at);
    }
    let grant = grant.unwrap();
    let (mut visit, job) = host.pick(at, |ws, hit| {
        case.live(ws, undo, undo);
        let (rev, row) = hit.resolve(ws, GRANT).unwrap();
        assert!(matches!(row, Node::Stack(s) if s.selected == undo));
        let (mut session, client) = LayoutSession::open(
            ws,
            LayoutPick {
                owner: GRANT.owner,
                revision: rev,
                row,
            },
            &[GRANT],
            grant,
            Arc::new(|| {}),
        )
        .unwrap();
        let proposal = if undo {
            client::undo(exchange(&mut session, &client, ws))
        } else {
            client::propose(INTENT, exchange(&mut session, &client, ws))
        }
        .unwrap();
        assert_eq!(proposal.description["action_permission"], "none");
        let layout = &proposal.explanation["declared"]["layout"];
        assert_eq!(layout["width"].as_f64(), Some(f64::from(case.width)));
        assert_eq!(
            layout["minimum"],
            if undo {
                280
            } else {
                0
            }
        );
        let queued = proposal
            .outcome(exchange(&mut session, &client, ws))
            .unwrap();
        assert_eq!(queued["state"], "queued");
        let job = session.prepare(ws).unwrap();
        (
            Visit {
                session,
                client,
                proposal,
            },
            job,
        )
    });
    let checked = thread::spawn(move || {
        job.run_inert(|_, old, new| {
            case.check(&old, undo, undo, false);
            case.check(new, !undo, undo, false);
            Ok(())
        })
    })
    .join()
    .unwrap()
    .unwrap();
    let inert = host.read(|ws| {
        let preview = visit.session.finish(ws, checked).unwrap();
        case.check(preview.inert_view(0).unwrap(), !undo, undo, true);
        preview.take_inert_workspace(ws, 0).unwrap()
    });
    assert!(inert.shell().keys().is_none());
    assert!(inert.slot("sidebar").is_none());
    let row = draw(inert);
    let current = fs::read_to_string(root.join(FILE)).unwrap();
    let patch = host.read(|ws| visit.session.approve(ws, &current).unwrap());
    (
        Approved {
            patch,
            visit: Some(visit),
        },
        row,
    )
}

// Unchanged widths have no client offer. The trusted operator still tests
// the shared edit here to detect unintended changes in other layouts.
fn control(
    host: &mut impl Host,
    case: Case,
    undo: bool,
    grant: Option<LayoutGrant>,
    root: &Path,
    draw: impl FnOnce(Workspace) -> Row,
    at: (f32, f32),
) -> (Approved, Row) {
    let site = "local TIME_BELOW_MINIMUM = 0";
    assert_eq!(ORIGINAL.matches(site).count(), 1);
    let mut before = ORIGINAL.to_owned();
    let mut after = ORIGINAL.replace(site, "local TIME_BELOW_MINIMUM = 280");
    if undo {
        std::mem::swap(&mut before, &mut after);
    }
    let (review, job) = host.pick(at, |ws, hit| {
        case.live(ws, undo, undo);
        let (rev, row) = hit.resolve(ws, GRANT).unwrap();
        assert!(matches!(row, Node::Stack(s) if s.selected == undo));
        if let Some(grant) = grant {
            let pick = LayoutPick {
                owner: GRANT.owner,
                revision: rev,
                row,
            };
            assert!(matches!(
                LayoutSession::open(ws, pick, &[GRANT], grant, Arc::new(|| {})),
                Err(moonframe_core::CaptureError::Denied)
            ));
        }
        let capture = ws.capture_component(GRANT.owner, rev, GRANT).unwrap();
        LocalReview::prepare(ws, "conversation-list", before, after, vec![(
            capture, GRANT,
        )])
        .unwrap()
    });
    let checked = thread::spawn(move || {
        job.run_inert(|_, old, new| {
            case.check(&old, undo, undo, false);
            case.check(new, !undo, undo, false);
            Ok(())
        })
    })
    .join()
    .unwrap()
    .unwrap();
    let mut preview = host.read(|ws| review.finish(ws, checked).unwrap());
    let inert = host.read(|ws| preview.take_inert_workspace(ws, 0).unwrap());
    let row = draw(inert);
    let current = fs::read_to_string(root.join(FILE)).unwrap();
    let patch = host.read(|ws| preview.approve(ws, &current).unwrap());
    (Approved { patch, visit: None }, row)
}

pub fn restored(root: &Path) {
    assert_eq!(fs::read_to_string(root.join(FILE)).unwrap(), ORIGINAL);
}
