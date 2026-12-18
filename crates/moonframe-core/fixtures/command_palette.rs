//! A real stateful component with a private command and two public commands.
//! The parent's counter distinguishes dispatch from successful delivery.
use moonframe_core::{ActionError, ActionPermission, ActionScope, Data, SemanticAction, Workspace};

pub const SHELL: &str = r#"
local palette = use "command-palette"
return mod {
    init = function() return { log = "" } end,
    update = function(state, msg)
        if type(msg) == "table" and msg.run then
            state.log ..= "|" .. msg.run
        end
    end,
    view = function(state)
        return ui.column {
            ui.text { "log:" .. state.log },
            palette {
                id = "demo", open = state.log == "", dismiss = "close",
                commands = {
                    { id = "reload", label = "Reload", action = "demo.choose",
                      disabled = true, disabled_reason = "Save changes first" },
                    { id = "theme", label = "Theme", action = "demo.choose" },
                    { id = "private", label = "Hidden" },
                },
            },
        }
    end,
}
"#;

const OWNER: &str = "shell/command-palette#demo";
const SCOPE: ActionScope<'_> = ActionScope {
    permission: ActionPermission::Operate,
    namespace: None,
};

fn target(id: &str) -> SemanticAction {
    SemanticAction {
        action: "demo.choose".into(),
        id: id.into(),
    }
}

pub fn check_open(ws: &Workspace) -> String {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    assert!(ws.view_actions("shell", SCOPE).unwrap().actions.is_empty());
    let catalog = ws.view_actions(OWNER, SCOPE).unwrap();
    let ids: Vec<_> = catalog
        .actions
        .iter()
        .map(|item| item.target.id.as_str())
        .collect();
    assert_eq!(ids, ["reload", "theme"]);
    let projection = ws
        .semantic_projection(OWNER, SCOPE, &catalog.revision)
        .unwrap();
    let Some(Data::List(actions)) = projection.get("actions") else {
        panic!("missing projected commands");
    };
    for (row, item) in actions.iter().zip(&catalog.actions) {
        assert_eq!(row.get("role"), Some(&Data::from("button")));
        assert_eq!(row.get("id"), Some(&Data::from(item.target.id.as_str())));
        assert_eq!(row.get("available"), Some(&Data::Bool(!item.disabled)));
    }
    assert_eq!(actions.len(), catalog.actions.len());
    let reload = target("reload");
    assert_eq!(
        ws.checked_action_reference(OWNER, SCOPE, &reload, &catalog.revision),
        Err(ActionError::Disabled),
    );
    let report = ws.explain_row(OWNER, &reload, false).unwrap();
    let declaration = report.get("declared").unwrap().get("action").unwrap();
    assert_eq!(declaration.get("enabled"), Some(&Data::Bool(false)));
    assert_eq!(declaration.get("reason"), Some(&Data::from("unavailable")));
    assert!(matches!(declaration.get("source_line"), Some(Data::Integer(line)) if *line > 0));
    catalog.revision
}

pub fn dispatch_filtered(ws: &mut Workspace, previous: &str) {
    let theme = target("theme");
    let catalog = ws.view_actions(OWNER, SCOPE).unwrap();
    assert_eq!(
        ws.semantic_projection(OWNER, SCOPE, previous),
        Err(ActionError::Stale)
    );
    assert_eq!(
        catalog
            .actions
            .iter()
            .map(|item| &item.target)
            .collect::<Vec<_>>(),
        [&theme]
    );
    assert_eq!(
        ws.invoke_action(OWNER, SCOPE, &theme, previous),
        Err(ActionError::Stale)
    );
    ws.invoke_action(OWNER, SCOPE, &theme, &catalog.revision)
        .unwrap();
}

pub fn check_closed(ws: &Workspace) {
    assert!(ws.view_actions(OWNER, SCOPE).unwrap().actions.is_empty());
    let state = ws.slot("shell").unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("log"), Some(&Data::from("|theme")));
}

use {
    moonframe_core::CaptureGrant,
    moonframe_providers::window_agent::{AgentClient, WindowAgent},
    serde_json::{Value, json},
};

#[derive(Clone, Copy, Debug)]
pub enum Pick {
    Disabled,
    Private,
    MissingInput,
}

impl Pick {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled | Self::MissingInput => "Reload",
            Self::Private => "Hidden",
        }
    }

    pub fn session(self) -> (WindowAgent, AgentClient) {
        let inputs: &[&str] = match self {
            Self::MissingInput => &[],
            _ => &["looks"],
        };
        let (agent, client) = WindowAgent::new(CaptureGrant {
            owner: OWNER,
            inputs,
        });
        (
            agent
                .with_actions(ActionPermission::Operate)
                .with_inspection(),
            client,
        )
    }

    /// Only the host knows the owner. The client uses discovery and the
    /// original pointer hit, without a label lookup or a catalog scan.
    pub fn verify(self, host: &str, mut send: impl FnMut(Value) -> Value) {
        let mut ask = |request: Value| {
            let reply = send(request.clone());
            for private in ["Save changes first", "Hidden"] {
                assert!(!reply.to_string().contains(private));
            }
            eprintln!(
                "pick-record {}",
                json!({"host":host,"case":format!("{self:?}"),"request":request,"reply":reply})
            );
            reply
        };
        let schema = ask(json!({"method":"describe"}));
        let method = schema["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["method"] == "picked")
            .unwrap();
        let status = ask(json!({"method":"status"}));
        let hit = ask(method.clone());
        if matches!(self, Self::MissingInput) {
            assert_eq!(status["state"], "rejected", "{status}");
            assert_eq!(status["error"]["code"], "denied");
            assert_eq!(hit["error"]["code"], "no_capture");
            return;
        }
        assert_eq!(status["state"], "ready", "{status}");
        if matches!(self, Self::Private) {
            assert_eq!(hit["error"]["code"], "missing", "{hit}");
            return;
        }
        assert_eq!(hit["revision"], status["revision"]);
        assert_eq!(hit["item"]["disabled"], true, "{hit}");
        assert_eq!(hit["item"]["id"], "reload");
        let request = |method: &str| {
            json!({
                "method":method,"owner":hit["owner"],"revision":hit["revision"],
                "action":hit["item"]["action"],"id":hit["item"]["id"]
            })
        };
        let report = ask(request("explain"));
        let action = &report["declared"]["action"];
        assert_eq!(action["reason"], "unavailable", "{report}");
        assert!(action["source_line"].is_u64() && action["availability_line"].is_u64());
        assert!(
            !report["observed"]["display_sites"]["text_owner_lines"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(ask(request("invoke"))["error"]["code"], "disabled");
    }
}
