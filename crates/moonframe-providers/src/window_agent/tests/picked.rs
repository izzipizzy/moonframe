//! The host knows the pick. The peer starts with only a private channel.
use {
    crate::window_agent::{AgentClient, WindowAgent},
    moonframe_core::{
        ActionPermission::{Operate, Read},
        AppLayer, CaptureGrant, Data, Roots, SemanticAction, Workspace,
    },
    serde_json::{Value, json},
    std::{fs, path::Path, sync::Arc},
    tempfile::TempDir,
};

const OWNER: &str = "shell/command-palette#demo";
const ACTION: &str = "demo.choose";
const ID: &str = "reload";

struct Host {
    agent: WindowAgent,
    client: AgentClient,
    ws: Workspace,
    _dir: TempDir,
}

impl Host {
    fn open(configure: impl FnOnce(WindowAgent) -> WindowAgent) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("main.luau"),
            include_str!("../../../../../app/components/demos/command-palette.luau"),
        )
        .unwrap();
        let roots = Roots::bundled(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
            vec![],
            AppLayer {
                path: dir.path().into(),
                keep: vec![],
            },
        );
        let mut ws = Workspace::open_for_window(roots, false, None, Default::default());
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: OWNER,
            inputs: &[],
        });
        let mut agent = configure(agent);
        agent.install(&mut ws, Arc::new(|| {}));
        Self {
            agent,
            client,
            ws,
            _dir: dir,
        }
    }

    fn pick(&mut self) {
        let revision = self.ws.capture_pick_revision(OWNER).unwrap();
        let target = SemanticAction {
            action: ACTION.into(),
            id: ID.into(),
        };
        self.ws
            .finish_capture_pick_with_action(|_| Some((OWNER.into(), Some((revision, target)))));
    }

    fn ask(&mut self, request: Value) -> Value {
        let metadata = matches!(request["method"].as_str(), Some("describe" | "status"));
        let before = self.ws.views_run();
        let receiver = self.client.submit(request).unwrap();
        assert!(!self.agent.drain_live(&mut self.ws));
        assert_eq!(self.ws.views_run(), before);
        let reply = receiver.try_recv().unwrap();
        if metadata || reply.get("error").is_some() {
            assert_redacted(&reply);
        }
        let text = reply.to_string();
        for secret in [
            "Save changes first",
            "Reload window",
            "cmd-r",
            "new-tab",
            "New terminal tab",
            "main.luau",
        ] {
            assert!(!text.contains(secret), "{text}");
        }
        reply
    }
}

fn assert_redacted(reply: &Value) {
    let text = reply.to_string();
    for secret in [OWNER, ACTION, ID] {
        assert!(!text.contains(secret), "{text}");
    }
}

fn follow_pick(mut ask: impl FnMut(Value) -> Value) -> (Value, Value) {
    let description = ask(json!({"method":"describe"}));
    let requests = description["requests"].as_array().unwrap();
    let picked = requests
        .iter()
        .find(|req| req["method"] == "picked")
        .unwrap();
    assert_eq!(picked, &json!({"method":"picked"}));
    let snapshot = ask(picked.clone());
    assert_eq!(snapshot["item"]["disabled"], true, "{snapshot}");
    let target = |method: &str| {
        assert!(requests.iter().any(|req| req["method"] == method));
        json!({
            "method":method, "owner":snapshot["owner"], "revision":snapshot["revision"],
            "action":snapshot["item"]["action"], "id":snapshot["item"]["id"]
        })
    };
    let report = ask(target("explain"));
    assert_eq!(
        report["declared"]["action"]["reason"], "unavailable",
        "{report}"
    );
    assert_eq!(report["declared"]["action"]["enabled"], false);
    assert_eq!(ask(target("invoke")), json!({"error":{"code":"disabled"}}));
    (snapshot, report)
}

#[test]
fn fresh_client_explains_the_picked_disabled_command_without_owner_or_target_hints() {
    let mut host = Host::open(|agent| agent.with_actions(Operate).with_inspection());
    host.pick();
    let (snapshot, report) = follow_pick(|request| host.ask(request));
    assert_eq!(snapshot["owner"], OWNER);
    assert_eq!(snapshot["item"]["action"], ACTION);
    assert_eq!(snapshot["item"]["id"], ID);
    assert_eq!(snapshot["permission"], "operate");
    assert_eq!(snapshot["item"]["selected"], false);
    let palette = include_str!("../../../../../app/components/command-palette.luau");
    let guard = palette
        .lines()
        .position(|line| line.contains("available = function"))
        .unwrap()
        + 1;
    assert_eq!(
        report["declared"]["action"]["availability_line"], guard,
        "{report}"
    );
    assert_eq!(
        snapshot,
        host.ask(json!({"method":"query","owner":OWNER,"action":ACTION,"id":ID}))
    );
    assert_eq!(host.ask(json!({"method":"picked"})), snapshot);
    let target = SemanticAction {
        action: ACTION.into(),
        id: ID.into(),
    };
    assert_eq!(
        report,
        crate::to_json(&host.ws.explain_row(OWNER, &target, false).unwrap())
    );
}

#[test]
fn capture_and_known_owner_inspection_never_disclose_the_pick() {
    for inspect in [false, true] {
        let mut host = Host::open(|agent| {
            if inspect {
                agent.with_inspection()
            } else {
                agent
            }
        });
        assert!(host.ws.capture_pick_revision(OWNER).is_none());
        // A renderer may still hold metadata from an earlier armed frame.
        host.ws.finish_capture_pick_with_action(|_| {
            Some((
                OWNER.into(),
                Some(("old-draw".into(), SemanticAction {
                    action: ACTION.into(),
                    id: ID.into(),
                })),
            ))
        });
        let description = host.ask(json!({"method":"describe"}));
        assert!(description.get("picked").is_none());
        let picked = json!({"method":"picked"});
        assert!(
            !description["requests"]
                .as_array()
                .unwrap()
                .contains(&picked)
        );
        let status = host.ask(json!({"method":"status"}));
        assert_eq!(status["state"], "ready", "{status}");
        assert_eq!(host.ask(picked), json!({"error":{"code":"unauthorized"}}));
    }
}

#[test]
fn missing_pick_cannot_fall_back_to_the_catalog_or_a_client_supplied_owner() {
    let mut host = Host::open(|agent| agent.with_actions(Read));
    let picked = json!({"method":"picked"});
    assert_eq!(
        host.ask(picked.clone()),
        json!({"error":{"code":"no_capture"}})
    );
    host.ws.finish_capture_pick(|_| Some(OWNER.into()));
    let catalog = host.ask(json!({"method":"actions"}));
    assert!(
        catalog["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == ID)
    );
    assert_eq!(
        host.ask(picked.clone()),
        json!({"error":{"code":"missing"}})
    );
    for request in [
        json!({"method":"picked","owner":OWNER}),
        json!({"method":"picked","owner":"other:menu"}),
        json!({"method":"picked","revision":catalog["revision"]}),
        json!({"method":"picked","namespace":"other"}),
    ] {
        assert_eq!(
            host.ask(request),
            json!({"error":{"code":"invalid_request"}})
        );
    }
    assert_eq!(
        host.ask(json!({"method":"release","revision":catalog["revision"]}))["released"],
        true
    );
    assert_eq!(host.ask(picked), json!({"error":{"code":"no_capture"}}));
}

#[test]
fn rejected_hits_cannot_reveal_a_private_or_outdated_target() {
    for (id, expected) in [("new-tab", "missing"), (ID, "stale")] {
        let mut host = Host::open(|agent| agent.with_actions(Read));
        let revision = host.ws.capture_pick_revision(OWNER).unwrap();
        if id == ID {
            host.ws
                .send(OWNER, OWNER, Data::map([("msg", "next".into())]));
        }
        let target = SemanticAction {
            action: ACTION.into(),
            id: id.into(),
        };
        host.ws
            .finish_capture_pick_with_action(|_| Some((OWNER.into(), Some((revision, target)))));
        assert_eq!(
            host.ask(json!({"method":"status"})),
            json!({"state":"rejected","error":{"code":expected}})
        );
        assert_eq!(
            host.ask(json!({"method":"picked"})),
            json!({"error":{"code":"no_capture"}})
        );
    }
}

#[test]
fn read_only_pick_expires_even_if_the_same_command_survives_filtering() {
    let mut host = Host::open(|agent| agent.with_actions(Read));
    host.pick();
    let picked = json!({"method":"picked"});
    let before = host.ask(picked.clone());
    assert_eq!(before["permission"], "read", "{before}");
    for (method, code) in [
        ("explain", "inspection_disabled"),
        ("invoke", "unauthorized"),
    ] {
        let request = json!({"method":method,"owner":OWNER,"revision":before["revision"],"action":ACTION,"id":ID});
        assert_eq!(host.ask(request), json!({"error":{"code":code}}));
    }
    for (filter, present) in [("reload", true), ("theme", false)] {
        host.ws.send(
            OWNER,
            OWNER,
            Data::map([("msg", "query".into()), ("value", filter.into())]),
        );
        let catalog = host.ask(json!({"method":"actions"}));
        assert_ne!(catalog["revision"], before["revision"]);
        assert_eq!(
            catalog["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["id"] == ID),
            present
        );
        assert_eq!(host.ask(picked.clone()), json!({"error":{"code":"stale"}}));
    }
}
