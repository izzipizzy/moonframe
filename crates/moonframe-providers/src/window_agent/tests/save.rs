//! Drive the shipped Source editor through one private JSON Lines session.
//! Only the host sees file paths, editor contents, and the two module sources.
mod proposals;

use {
    crate::window_agent::{AgentClient, EditPermission, WindowAgent},
    moonframe_core::{
        Acting, ActionPermission, AppLayer, CaptureGrant, DEVTOOLS, Data, Devtools, Input, Request,
        Roots, TextOf, ViewAct, ViewNode, Workspace, with_fields,
    },
    serde_json::{Value, json},
    std::{
        fs,
        io::{self, BufRead, BufReader, Write},
        path::Path,
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    },
};

const DEVTOOLS_SOURCE: &str = include_str!("../../../../../app/mods/devtools/main.luau");
const HINT: &str = "saves, and the window reloads";
const REVIEWED: &str = "saves and reloads this window";
const ORIGINAL: &str = "return mod {view=function() return ui.text 'private baseline' end}";
const TYPED: &str = "return mod {view=function() return ui.text 'private draft' end}";

fn open_source(dir: &Path) -> Workspace {
    let file = dir.join("main.luau");
    fs::write(&file, ORIGINAL).unwrap();
    let path = file.to_str().unwrap();
    let roots = Roots::bundled(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        vec![],
        AppLayer {
            path: dir.into(),
            keep: vec![DEVTOOLS.into()],
        },
    );
    let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.send(
        DEVTOOLS,
        DEVTOOLS,
        Data::map([("select_tab", "source".into())]),
    );
    ws.app_topic(
        "selection",
        DEVTOOLS,
        Data::map([
            ("mod", "shell".into()),
            ("file", path.into()),
            ("element", "private pick".into()),
        ]),
    );
    // Fulfill only the read for this disposable shell.
    let reply = ws
        .take_requests()
        .into_iter()
        .find_map(|(owner, request)| match request {
            Request::Devtools(Devtools::Read {
                path: requested,
                reply,
            }) if owner == DEVTOOLS && requested == path => Some(reply),
            _ => None,
        })
        .expect("expected a read of the selected shell");
    assert!(reply.get("ticket").is_some());
    let fields = [("text".into(), fs::read_to_string(file).unwrap().into())].into();
    ws.send(DEVTOOLS, DEVTOOLS, with_fields(&reply, fields));
    ws
}

fn editor(ws: &Workspace) -> ViewNode {
    ws.view_tree(DEVTOOLS, &|name| name == DEVTOOLS, &|_, _| None)
        .unwrap()
        .nodes
        .into_iter()
        .find(|node| node.role == "textbox")
        .unwrap()
}

fn type_draft(ws: &mut Workspace) {
    let Acting::Fill {
        owner,
        change: Some(change),
        text,
        ..
    } = ws
        .view_act(
            DEVTOOLS,
            &|name| name == DEVTOOLS,
            &editor(ws).reference,
            &ViewAct::Fill(TYPED.into()),
        )
        .unwrap()
    else {
        panic!("missing Source change handler")
    };
    assert_eq!(owner, DEVTOOLS);
    ws.send(&owner, &owner, Input::message(&change, &text));
}

fn check_draw(ws: &Workspace, hint: &str, text: &str) {
    let drawn = ws.drawn_text(&TextOf::Mod(DEVTOOLS.into())).unwrap();
    assert!(drawn.contains(hint));
    assert!(!drawn.contains(if hint == HINT {
        REVIEWED
    } else {
        HINT
    }));
    let state = ws.slot(DEVTOOLS).unwrap().state().unwrap().unwrap();
    let file = state.get("source").unwrap();
    assert_eq!(file.get("text"), Some(&Data::from(text)));
    assert_eq!(file.get("loaded"), Some(&Data::from(ORIGINAL)));
    assert_eq!(editor(ws).value.as_deref(), Some(text));
}

struct Stream {
    agent: WindowAgent,
    commands: io::PipeWriter,
    replies: mpsc::Receiver<String>,
    wakes: mpsc::Receiver<()>,
    worker: thread::JoinHandle<io::Result<()>>,
    reader: thread::JoinHandle<()>,
}

impl Stream {
    fn open(ws: &mut Workspace, mut agent: WindowAgent, client: AgentClient) -> Self {
        let (wake, wakes) = mpsc::channel();
        agent.install(
            ws,
            Arc::new(move || {
                let _ = wake.send(());
            }),
        );
        ws.finish_capture_pick(|_| Some(DEVTOOLS.into()));
        let (input, commands) = io::pipe().unwrap();
        let (output, replies) = io::pipe().unwrap();
        let worker = thread::spawn(move || client.serve(BufReader::new(input), replies));
        // Bound the wait even if a regression loses a reply or an EOF wake.
        let (lines, replies) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if lines.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self {
            agent,
            commands,
            replies,
            wakes,
            worker,
            reader,
        }
    }

    fn close(mut self, ws: &mut Workspace) {
        drop(self.commands);
        self.wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!self.agent.drain_live(ws));
        self.worker.join().unwrap().unwrap();
        self.reader.join().unwrap();
        assert_eq!(
            self.replies.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        );
    }

    fn drain(&mut self, ws: &mut Workspace) -> bool {
        self.wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        self.agent.drain_live(ws)
    }

    fn ask(&mut self, ws: &mut Workspace, request: Value) -> Value {
        writeln!(self.commands, "{request}").unwrap();
        if request["method"] == "preview" || request["method"] == "propose" {
            // Preparation hands a baseline job to the actual serve thread.
            // Only its return can cause the second wake before the reply.
            assert!(!self.drain(ws));
            check_draw(ws, HINT, ORIGINAL);
        }
        let changed = self.drain(ws);
        let line = self.replies.recv_timeout(Duration::from_secs(5)).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        // Check decoded strings too, including JSON escapes.
        let decoded = reply.to_string();
        for forbidden in [
            "private",
            "main.luau",
            "return mod",
            "ui.text",
            HINT,
            REVIEWED,
            "/",
        ] {
            assert!(!decoded.contains(forbidden), "private data in stream reply");
        }
        assert_eq!(
            changed,
            reply["applied"] == true || reply["recovered"] == true
        );
        reply
    }

    fn edit(&mut self, ws: &mut Workspace, method: &str, ticket: &Value) -> Value {
        self.ask(ws, json!({"method":method,"revision":ticket["revision"]}))
    }

    // The peer starts with no owner or target identifiers. Confirm the
    // intended control by its declared effects, never its position or label.
    fn discover_save(&mut self, ws: &mut Workspace) -> Value {
        let description = self.ask(ws, json!({"method":"describe"}));
        let discover = json!({"method":"actions"});
        assert!(
            description["requests"]
                .as_array()
                .unwrap()
                .contains(&discover)
        );
        let catalog = self.ask(ws, discover);
        let mut found = None;
        for item in catalog["actions"].as_array().unwrap() {
            if item["disabled"] != true || item["supported"] != true || item["ambiguous"] != false {
                continue;
            }
            let target = json!({
                "owner":catalog["owner"], "action":item["action"], "id":item["id"]
            });
            let (snapshot, report) = self.inspect(ws, &target);
            assert_eq!(snapshot["revision"], catalog["revision"]);
            assert_eq!(&snapshot["item"], item);
            if report["declared"]["action"]["effects"] == json!(["write", "reload"]) {
                assert!(
                    found.is_none(),
                    "more than one disabled write and reload action"
                );
                found = Some(target);
            }
        }
        found.expect("no disabled write and reload action")
    }

    fn inspect(&mut self, ws: &mut Workspace, target: &Value) -> (Value, Value) {
        let mut request = target.clone();
        request["method"] = json!("query");
        let snapshot = self.ask(ws, request.clone());
        request["method"] = json!("explain");
        request["revision"] = snapshot["revision"].clone();
        let report = self.ask(ws, request);
        (snapshot, report)
    }

    fn explain(&mut self, ws: &mut Workspace, target: &Value, reason: &str) -> Value {
        let (snapshot, report) = self.inspect(ws, target);
        let dirty = reason == "dirty";
        assert_eq!(snapshot["permission"], "read", "{snapshot}");
        assert_eq!(snapshot["item"]["disabled"], !dirty);
        assert_eq!(report["observed"]["disabled"], !dirty, "{report}");
        assert!(report["observed"]["module_path"].is_null());
        let action = &report["declared"]["action"];
        assert_eq!(action["reason"], reason);
        assert_eq!(action["enabled"], dirty);
        assert_eq!(action["effects"], json!(["write", "reload"]));
        let mut target = target.clone();
        target["revision"] = snapshot["revision"].clone();
        target["method"] = json!("invoke");
        assert_eq!(
            self.ask(ws, target),
            json!({"error":{"code":"unauthorized"}})
        );
        snapshot
    }
}

#[test]
fn recover_the_source_hint_after_typing_without_granting_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = open_source(dir.path());
    assert_eq!(DEVTOOLS_SOURCE.matches(HINT).count(), 1);
    let (agent, client) = WindowAgent::new(CaptureGrant {
        owner: DEVTOOLS,
        inputs: &[],
    });
    let agent = agent
        .with_inspection()
        .with_actions(ActionPermission::Read)
        .with_edit(
            DEVTOOLS_SOURCE,
            DEVTOOLS_SOURCE.replace(HINT, REVIEWED),
            EditPermission::ApplyUndoAndRecover,
        );
    let mut stream = Stream::open(&mut ws, agent, client);
    let ready = stream.ask(&mut ws, json!({"method":"status"}));
    assert_eq!(ready["state"], "ready", "{ready}");
    assert_eq!(ready["summary"]["inputs"], 0);
    check_draw(&ws, HINT, ORIGINAL);
    let target = stream.discover_save(&mut ws);
    assert_eq!(
        target,
        json!({"owner":DEVTOOLS,"action":"devtools.save","id":"source"})
    );
    let initial = stream.explain(&mut ws, &target, "clean");
    assert_eq!(initial["revision"], ready["revision"]);
    let mut subscribe = target.clone();
    subscribe["method"] = json!("subscribe");
    subscribe["revision"] = initial["revision"].clone();
    let watch = stream.ask(&mut ws, subscribe);
    assert_eq!(watch["subscribed"], true);
    let preview = stream.edit(&mut ws, "preview", &ready);
    assert_eq!(preview["changed_texts"], 1, "{preview}");
    check_draw(&ws, HINT, ORIGINAL);
    assert_eq!(stream.edit(&mut ws, "verify", &ready)["matches"], true);
    let applied = stream.edit(&mut ws, "apply", &preview);
    assert_eq!(applied["applied"], true, "{applied}");
    check_draw(&ws, REVIEWED, ORIGINAL);
    assert_eq!(stream.edit(&mut ws, "verify", &ready)["matches"], false);
    let clean = stream.explain(&mut ws, &target, "clean");
    assert_ne!(clean["revision"], initial["revision"]);
    assert_eq!(clean["revision"], applied["revision"]);

    let changes = json!({"method":"changes","owner":target["owner"]});
    assert_eq!(stream.ask(&mut ws, changes.clone()), json!({"changes":[]}));
    type_draft(&mut ws);
    let dirty = stream.explain(&mut ws, &target, "dirty");
    assert_eq!(
        stream.ask(&mut ws, changes.clone()),
        json!({"changes":[dirty]})
    );
    assert_ne!(dirty["revision"], clean["revision"]);
    let undo = stream.edit(&mut ws, "undo", &applied);
    assert_eq!(undo, json!({"error":{"code":"stale"}}));
    let recovery = stream.edit(&mut ws, "preview_recovery", &applied);
    assert_eq!(recovery["changed_texts"], 1, "{recovery}");
    check_draw(&ws, REVIEWED, TYPED);
    let restored = stream.edit(&mut ws, "recover", &recovery);
    assert_eq!(restored["recovered"], true, "{restored}");
    check_draw(&ws, HINT, TYPED);
    // Recovery restores the hint but deliberately keeps the new editor value.
    assert_eq!(stream.edit(&mut ws, "verify", &ready)["matches"], false);
    let catalog = stream.ask(&mut ws, json!({"method":"actions"}));
    assert_eq!(catalog["owner"], target["owner"]);
    assert_eq!(catalog["revision"], restored["revision"]);
    let current = stream.explain(&mut ws, &target, "dirty");
    assert_eq!(current["revision"], restored["revision"]);
    assert_ne!(current["revision"], dirty["revision"]);
    assert_eq!(stream.ask(&mut ws, changes), json!({"changes":[]}));
    assert_eq!(
        stream.edit(&mut ws, "release", &ready),
        json!({"released":true})
    );
    assert_eq!(
        stream.ask(&mut ws, json!({"method":"actions"})),
        json!({"error":{"code":"no_capture"}})
    );
    stream.close(&mut ws);
    check_draw(&ws, HINT, TYPED);
    assert!(ws.take_requests().is_empty());
    assert_eq!(
        fs::read_to_string(dir.path().join("main.luau")).unwrap(),
        ORIGINAL
    );
}
