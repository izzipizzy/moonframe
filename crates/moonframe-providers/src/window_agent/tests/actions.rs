use {
    crate::window_agent::{
        AgentClient, EditPermission, WindowAgent,
        tests::{GRANT, NOTE, app, inbox},
    },
    moonframe_core::{ActionPermission, Data, Workspace},
    serde_json::{Value, json},
    std::{fs, sync::Arc},
};

struct Session {
    agent: WindowAgent,
    client: AgentClient,
}

impl Session {
    fn install(ws: &mut Workspace, mut agent: WindowAgent, client: AgentClient) -> Self {
        agent.install(ws, Arc::new(|| {}));
        Self { agent, client }
    }

    fn ask(&mut self, ws: &mut Workspace, input: Value) -> Value {
        let before = ws.views_run();
        let receiver = self.client.submit(input).unwrap();
        let changed = self.agent.drain_live(ws);
        let reply = receiver.try_recv().unwrap();
        assert_eq!(
            changed,
            reply["dispatched"] == true || reply["applied"] == true || reply["recovered"] == true,
            "{reply}"
        );
        if !changed {
            assert_eq!(before, ws.views_run());
        }
        for secret in [
            "private",
            "Kai Chen",
            "Can we move",
            "main.luau",
            "conversation-list",
        ] {
            assert!(!reply.to_string().contains(secret), "{reply}");
        }
        reply
    }
}

fn target(method: &str, revision: &Value) -> Value {
    json!({"method":method, "owner":"inbox","action":"inbox.open","id":"1","revision":revision})
}

#[test]
fn capture_and_edit_grants_do_not_authorize_actions() {
    for edit in [false, true] {
        let (mut ws, grant) = inbox();
        let (agent, client) = WindowAgent::new(grant);
        let agent = if edit {
            agent.with_edit(NOTE, NOTE, EditPermission::ApplyUndoAndRecover)
        } else {
            agent
        };
        let mut session = Session::install(&mut ws, agent, client);
        session.agent = session
            .agent
            .with_actions(ActionPermission::Operate)
            .with_inspection();
        ws.finish_capture_pick(|_| Some("inbox".into()));
        let description = session.ask(&mut ws, json!({"method":"describe"}));
        assert!(description.get("action_permission").is_none());
        assert!(!description.to_string().contains("projection"));
        let revision = json!(ws.component_revision("inbox", grant).unwrap());
        for input in [
            json!({"method":"actions"}),
            json!({"method":"actions","owner":"inbox"}),
            json!({"method":"query","owner":"inbox","action":"inbox.open","id":"1"}),
            json!({"method":"projection","owner":"inbox","revision":revision}),
            target("subscribe", &revision),
            target("invoke", &revision),
            target("explain", &revision),
        ] {
            assert_eq!(
                session.ask(&mut ws, input),
                json!({"error":{"code":"unauthorized"}})
            );
        }
    }
}

#[test]
fn only_the_picked_instance_and_explicit_permissions_are_available() {
    for inspect in [false, true] {
        let (mut ws, grant) = inbox();
        let (agent, client) = WindowAgent::new(grant);
        let agent = if inspect {
            agent.with_inspection()
        } else {
            agent.with_actions(ActionPermission::Read)
        };
        let mut session = Session::install(&mut ws, agent, client);
        let list = json!({"method":"actions","owner":"inbox"});
        let discover = json!({"method":"actions"});
        let unavailable = if inspect {
            "unauthorized"
        } else {
            "no_capture"
        };
        assert_eq!(
            session.ask(&mut ws, discover.clone())["error"]["code"],
            unavailable
        );
        assert_eq!(
            session.ask(&mut ws, list.clone())["error"]["code"],
            "no_capture"
        );
        ws.finish_capture_pick(|_| Some("inbox".into()));
        let mut ask = |input| session.ask(&mut ws, input);
        let description = ask(json!({"method":"describe"}));
        assert_eq!(description["action_permission"], "read");
        assert_eq!(description["inspection_enabled"], inspect);
        assert!(!description.to_string().contains("invoke"));
        assert!(!description.to_string().contains("inbox"));
        assert_eq!(
            description["requests"]
                .as_array()
                .unwrap()
                .contains(&discover),
            !inspect
        );
        assert_eq!(
            ask(json!({"method":"actions","owner":"shell"}))["error"]["code"],
            "unauthorized"
        );
        let catalog = ask(list.clone());
        assert_eq!(catalog["permission"], "read", "{catalog}");
        let picked = ask(discover.clone());
        if inspect {
            assert_eq!(picked, json!({"error":{"code":"unauthorized"}}));
        } else {
            assert_eq!(picked, catalog);
        }
        for malformed in [
            json!({"method":"actions","revision":catalog["revision"]}),
            json!({"method":"actions","permission":"operate"}),
            json!({"method":"actions","id":"1"}),
            json!({"method":"changes"}),
        ] {
            assert_eq!(ask(malformed), json!({"error":{"code":"invalid_request"}}));
        }
        assert!(
            catalog["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["action"] == "inbox.open" && item["id"] == "1")
        );
        let token = &catalog["revision"];
        let projection = json!({"method":"projection","owner":"inbox","revision":token});
        assert_eq!(description["projection"]["permission"], "read");
        assert_eq!(ask(projection.clone())["revision"], *token);
        assert_eq!(
            ask(target("invoke", token))["error"]["code"],
            "unauthorized"
        );
        let explanation = ask(target("explain", token));
        if inspect {
            assert_eq!(explanation["observed"]["selected"], false, "{explanation}");
            assert!(explanation["observed"]["module_path"].is_null());
        } else {
            assert_eq!(explanation["error"]["code"], "inspection_disabled");
        }
        assert_eq!(ask(target("subscribe", token))["subscribed"], true);
        assert_eq!(
            ask(json!({"method":"release","revision":token}))["released"],
            true
        );
        assert_eq!(ask(projection)["error"]["code"], "no_capture");
        assert_eq!(ask(list)["error"]["code"], "no_capture");
        assert_eq!(ask(discover)["error"]["code"], unavailable);
    }
}

#[test]
fn rejected_picks_and_revoked_connections_never_disclose_the_owner() {
    let (_dir, mut ws) = app();
    let discover = json!({"method":"actions"});
    for pick in [None, Some("shell")] {
        let (agent, client) = WindowAgent::new(GRANT);
        let mut session =
            Session::install(&mut ws, agent.with_actions(ActionPermission::Read), client);
        ws.finish_capture_pick(|_| pick.map(String::from));
        ws.finish_capture_pick(|_| panic!("reused a rejected grant"));
        assert_eq!(
            session.ask(&mut ws, discover.clone()),
            json!({"error":{"code":"no_capture"}})
        );
    }
    for close_window in [false, true] {
        let (agent, client) = WindowAgent::new(GRANT);
        let mut session =
            Session::install(&mut ws, agent.with_actions(ActionPermission::Read), client);
        ws.finish_capture_pick(|_| Some(GRANT.owner.into()));
        let pending = session.client.submit(discover.clone()).unwrap();
        if close_window {
            assert!(!session.agent.close(&mut ws));
            assert_eq!(
                session.client.submit(discover.clone()).unwrap_err(),
                "disconnected"
            );
        } else {
            drop(session.client);
            assert!(!session.agent.drain_live(&mut ws));
        }
        assert_eq!(
            pending.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
    }
}

#[test]
fn discovery_rechecks_the_input_grant_on_a_new_draw() {
    let (dir, mut ws) = app();
    let (agent, client) = WindowAgent::new(GRANT);
    let mut session = Session::install(&mut ws, agent.with_actions(ActionPermission::Read), client);
    ws.finish_capture_pick(|_| Some(GRANT.owner.into()));
    let discover = json!({"method":"actions"});
    let catalog = session.ask(&mut ws, discover.clone());
    assert_eq!(catalog["owner"], GRANT.owner);
    let projection =
        json!({"method":"projection","owner":GRANT.owner,"revision":catalog["revision"]});
    assert_eq!(
        session.ask(&mut ws, projection.clone())["actions"],
        json!([])
    );
    fs::write(
        dir.path().join("mods/note/main.luau"),
        NOTE.replace("privateTopic", "anotherTopic"),
    )
    .unwrap();
    ws.reload();
    assert_eq!(
        session.ask(&mut ws, projection),
        json!({"error":{"code":"denied"}})
    );
    assert_eq!(
        session.ask(&mut ws, discover),
        json!({"error":{"code":"denied"}})
    );
}

#[test]
fn dispatch_changes_once_and_native_input_is_observed_on_demand() {
    let (mut ws, grant) = inbox();
    let (agent, client) = WindowAgent::new(grant);
    let mut session = Session::install(
        &mut ws,
        agent
            .with_actions(ActionPermission::Operate)
            .with_inspection(),
        client,
    );
    ws.finish_capture_pick(|_| Some("inbox".into()));
    let query = json!({"method":"query","owner":"inbox","action":"inbox.open","id":"1"});
    let changes = json!({"method":"changes","owner":"inbox"});
    let before = session.ask(&mut ws, query.clone());
    let old = &before["revision"];
    let discover = json!({"method":"actions"});
    let picked = session.ask(&mut ws, discover.clone());
    assert_eq!(picked["owner"], grant.owner);
    assert_eq!(picked["permission"], "operate");
    assert_eq!(&picked["revision"], old);
    assert_eq!(before["item"]["selected"], false, "{before}");
    assert_eq!(
        session.ask(&mut ws, target("subscribe", old))["subscribed"],
        true
    );
    assert_eq!(
        session.ask(&mut ws, target("subscribe", old))["error"]["code"],
        "already_subscribed"
    );
    assert_eq!(session.ask(&mut ws, changes.clone()), json!({"changes":[]}));
    let dispatched = session.ask(&mut ws, target("invoke", old));
    let after = session.ask(&mut ws, query);
    assert_eq!(after["item"]["selected"], true, "{dispatched} {after}");
    assert_ne!(old, &after["revision"]);
    assert_eq!(
        session.ask(&mut ws, discover)["revision"],
        after["revision"]
    );
    assert_eq!(dispatched, json!({"dispatched":true,"changes":[after]}));
    assert_eq!(
        session.ask(&mut ws, target("explain", &after["revision"]))["observed"]["selected"],
        true
    );
    assert_eq!(session.ask(&mut ws, changes.clone()), json!({"changes":[]}));
    ws.send("inbox", "inbox", Data::map([("select", Data::from("2"))]));
    let external = session.ask(&mut ws, changes.clone());
    assert_eq!(external["changes"][0]["item"]["selected"], false);
    assert_eq!(session.ask(&mut ws, changes.clone()), json!({"changes":[]}));
    let stop = json!({"method":"unsubscribe","owner":"inbox"});
    assert_eq!(
        session.ask(&mut ws, stop.clone()),
        json!({"unsubscribed":true})
    );
    assert_eq!(
        session.ask(&mut ws, stop)["error"]["code"],
        "not_subscribed"
    );
    for method in ["subscribe", "invoke", "explain"] {
        assert_eq!(
            session.ask(&mut ws, target(method, old))["error"]["code"],
            "stale"
        );
    }
}

#[test]
fn same_name_remount_ends_watch_and_cannot_be_rediscovered_or_operated() {
    let (dir, mut ws) = app();
    fs::write(
        dir.path().join("mods/note/main.luau"),
        NOTE.replace("msg=", r#"semantic={action="note.open",id="1"},msg="#),
    )
    .unwrap();
    ws.reload();
    let (agent, client) = WindowAgent::new(GRANT);
    let mut session = Session::install(
        &mut ws,
        agent
            .with_actions(ActionPermission::Operate)
            .with_inspection(),
        client,
    );
    ws.finish_capture_pick(|_| Some(GRANT.owner.into()));
    let request = |method: &str, revision: &str| json!({"method":method,"owner":GRANT.owner,"action":"note.open","id":"1","revision":revision});
    let old = ws.component_revision(GRANT.owner, GRANT).unwrap();
    let discover = json!({"method":"actions"});
    assert_eq!(session.ask(&mut ws, discover.clone())["owner"], GRANT.owner);
    let (_other_dir, mut other) = app();
    assert_eq!(
        session.ask(&mut other, discover.clone()),
        json!({"error":{"code":"stale"}})
    );
    let subscribed = session.ask(&mut ws, request("subscribe", &old));
    assert_eq!(subscribed["subscribed"], true, "{subscribed}");
    ws.send("shell", "shell", Data::Nil);
    ws.send("shell", "shell", Data::Nil);
    let new = ws.component_revision(GRANT.owner, GRANT).unwrap();
    assert_ne!(new, old);
    let changes = json!({"method":"changes","owner":GRANT.owner});
    assert_eq!(
        session.ask(&mut ws, changes.clone()),
        json!({"changes":[{"owner":GRANT.owner,"subscribed":false,"error":{"code":"stale"}}]})
    );
    assert_eq!(
        session.ask(&mut ws, changes)["error"]["code"],
        "not_subscribed"
    );
    for input in [
        discover,
        json!({"method":"actions","owner":GRANT.owner}),
        json!({"method":"query","owner":GRANT.owner,"action":"note.open","id":"1"}),
        json!({"method":"projection","owner":GRANT.owner,"revision":new}),
        request("invoke", &new),
        request("subscribe", &new),
        request("explain", &new),
    ] {
        assert_eq!(session.ask(&mut ws, input)["error"]["code"], "stale");
    }
}

#[test]
fn live_invocation_after_approved_edit_survives_recovery() {
    const SOURCE: &str =
        include_str!("../../../../moonframe-app/examples/window_agent/mods/inbox/main.luau");
    let (mut ws, grant) = inbox();
    let (agent, client) = WindowAgent::new(grant);
    let agent = agent.with_actions(ActionPermission::Operate).with_edit(
        SOURCE,
        SOURCE.replace("Can we move our call to 2?", "Unsent message"),
        EditPermission::ApplyUndoAndRecover,
    );
    let mut session = Session::install(&mut ws, agent, client);
    ws.finish_capture_pick(|_| Some("inbox".into()));
    let mut ask = |input| session.ask(&mut ws, input);
    let description = ask(json!({"method":"describe"}));
    assert_eq!(description["action_permission"], "operate");
    assert_eq!(description["inspection_enabled"], false);
    assert_eq!(description["permission"], "apply_undo_and_recover");
    let status = ask(json!({"method":"status"}));
    let original = &status["revision"];
    assert_eq!(ask(target("subscribe", original))["subscribed"], true);
    let preview = ask(json!({"method":"preview","revision":original}));
    let applied = ask(json!({"method":"apply","revision":preview["revision"]}));
    assert_eq!(applied["applied"], true, "{applied}");
    assert_eq!(ask(target("invoke", original))["error"]["code"], "stale");
    let changes = json!({"method":"changes","owner":"inbox"});
    assert_eq!(ask(changes.clone()), json!({"changes":[]}));
    let invoked = ask(target("invoke", &applied["revision"]));
    assert_eq!(invoked["changes"][0]["item"]["selected"], true, "{invoked}");
    assert_eq!(
        ask(json!({"method":"undo","revision":applied["revision"]}))["error"]["code"],
        "stale"
    );
    let recovery = ask(json!({"method":"preview_recovery","revision":applied["revision"]}));
    let recovered = ask(json!({"method":"recover","revision":recovery["revision"]}));
    assert_eq!(recovered["recovered"], true, "{recovered}");
    assert_eq!(ask(changes), json!({"changes":[]}));
    let item = ask(json!({"method":"query","owner":"inbox","action":"inbox.open","id":"1"}));
    assert_eq!(item["revision"], recovered["revision"]);
    assert_eq!(item["item"]["selected"], true);
}

#[test]
fn projection_follows_the_picked_live_draw_without_consuming_changes() {
    let (mut ws, grant) = inbox();
    let (agent, client) = WindowAgent::new(grant);
    let mut session = Session::install(
        &mut ws,
        agent.with_actions(ActionPermission::Operate),
        client,
    );
    let projection =
        |revision: &Value| json!({"method":"projection","owner":"inbox","revision":revision});
    for invalid in [
        json!({"method":"projection","owner":"inbox","source":"true"}),
        json!({"method":"projection","revision":"r","permission":"operate"}),
        json!({"method":"projection","owner":"inbox","revision":"r","change":"edit"}),
    ] {
        assert_eq!(
            session.client.submit(invalid).unwrap_err(),
            "invalid_request"
        );
    }
    assert_eq!(
        session.ask(&mut ws, projection(&json!("r")))["error"]["code"],
        "no_capture"
    );
    ws.finish_capture_pick(|_| Some("inbox".into()));
    let catalog = session.ask(&mut ws, json!({"method":"actions"}));
    let old = &catalog["revision"];
    let item = |reply: Value| {
        assert_eq!(reply["permission"], "operate", "{reply}");
        reply["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["action"] == "inbox.open" && item["id"] == "1")
            .unwrap()
            .clone()
    };
    let before = item(session.ask(&mut ws, projection(old)));
    assert_eq!(before["selected"], false);
    assert_eq!(before["available"], true);
    assert_eq!(
        session.ask(&mut ws, target("subscribe", old))["subscribed"],
        true
    );
    ws.send("inbox", "inbox", Data::map([("select", Data::from("1"))]));
    assert_eq!(
        session.ask(&mut ws, projection(old)),
        json!({"error":{"code":"stale"}})
    );
    let current = session.ask(&mut ws, json!({"method":"actions"}));
    let after = item(session.ask(&mut ws, projection(&current["revision"])));
    assert_eq!(after["selected"], true);
    let changes = session.ask(&mut ws, json!({"method":"changes","owner":"inbox"}));
    assert_eq!(changes["changes"][0]["revision"], current["revision"]);
}
