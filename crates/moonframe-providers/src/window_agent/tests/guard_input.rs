//! A picked tab can disclose one approved argument without disclosing its neighbours.
use {
    crate::window_agent::{AgentClient, WindowAgent},
    moonframe_core::{ActionPermission, CaptureGrant, Data, SHELL, SemanticAction, Workspace},
    serde_json::{Value, json},
    std::{fs, sync::Arc},
    tempfile::TempDir,
};

const CLOSE: &str = "demo.close";

fn close(id: &str) -> SemanticAction {
    SemanticAction {
        action: CLOSE.into(),
        id: id.into(),
    }
}

struct Tabs {
    _dir: TempDir,
    ws: Workspace,
    client: AgentClient,
    agent: WindowAgent,
    revision: String,
}

impl Tabs {
    fn open(permit: Option<(&str, &str)>, inspect: bool, picked: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/components");
        let components = dir.path().join("components");
        fs::create_dir(&components).unwrap();
        for file in ["tabs.luau", "segmented.luau"] {
            fs::copy(app.join(file), components.join(file)).unwrap();
        }
        fs::copy(app.join("demos/tabs.luau"), dir.path().join("main.luau")).unwrap();
        let mut ws = Workspace::open(dir.path(), false);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: SHELL,
            inputs: &[],
        });
        let mut agent = agent.with_actions(ActionPermission::Read);
        if let Some((id, name)) = permit {
            agent = agent.with_guard_input(close(id), name);
        }
        if inspect {
            agent = agent.with_inspection();
        }
        agent.install(&mut ws, Arc::new(|| {}));
        let revision = ws.capture_pick_revision(SHELL).unwrap();
        ws.finish_capture_pick_with_action(|_| {
            Some((SHELL.into(), Some((revision.clone(), close(picked)))))
        });
        Self {
            _dir: dir,
            ws,
            client,
            agent,
            revision,
        }
    }

    fn ask(&mut self, input: Value) -> Value {
        let views = self.ws.views_run();
        let rx = self.client.submit(input).unwrap();
        assert!(!self.agent.drain_live(&mut self.ws));
        assert_eq!(views, self.ws.views_run());
        let reply = rx.try_recv().unwrap();
        for text in ["ledger-api", "harbor-docs", "private-name", "main.luau"] {
            assert!(!reply.to_string().contains(text), "{reply}");
        }
        reply
    }

    fn explain(&self, id: &str) -> Value {
        json!({"method":"explain","owner":SHELL,"action":CLOSE,"id":id,"revision":self.revision})
    }
}

fn redacted(reply: &Value) {
    assert!(reply["declared"].get("availability_input").is_none());
    assert!(!reply.to_string().contains("pinned"), "{reply}");
    assert!(
        reply["unknown"]
            .as_array()
            .unwrap()
            .contains(&json!("availability_inputs"))
    );
}

#[test]
fn one_grant_follows_only_the_picked_action_and_original_draw() {
    let mut tabs = Tabs::open(Some(("api", "pinned")), true, "api");
    let picked = tabs.ask(json!({"method":"picked"}));
    assert_eq!(picked["item"]["id"], "api", "{picked}");
    let mut request = tabs.explain("api");
    let reply = tabs.ask(request.clone());
    assert_eq!(
        reply["declared"]["availability_input"],
        json!({
            "name":"pinned","value":true,"source":"guard_argument","revision":picked["revision"]
        }),
        "{reply}"
    );
    redacted(&tabs.ask(tabs.explain("docs")));
    tabs.ws.send(SHELL, SHELL, Data::from("toggle-pin"));
    assert_eq!(tabs.ask(request.clone())["error"]["code"], "stale");
    let latest = tabs.ask(json!({"method":"query","owner":SHELL,"action":CLOSE,"id":"api"}));
    assert_eq!(latest["item"]["disabled"], false);
    request["revision"] = latest["revision"].clone();
    redacted(&tabs.ask(request));
}

#[test]
fn client_cannot_supply_or_redirect_a_grant() {
    for permit in [
        None,
        Some(("api", "private-name")),
        Some(("docs", "pinned")),
    ] {
        let mut tabs = Tabs::open(permit, true, "api");
        redacted(&tabs.ask(tabs.explain("api")));
        redacted(&tabs.ask(tabs.explain("docs")));
        let mut forged = tabs.explain("api");
        forged["guard_input"] = json!("pinned");
        assert_eq!(tabs.client.submit(forged).unwrap_err(), "invalid_request");
    }
    let mut tabs = Tabs::open(Some(("api", "pinned")), false, "api");
    assert_eq!(
        tabs.ask(tabs.explain("api"))["error"]["code"],
        "inspection_disabled"
    );
}
