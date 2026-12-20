use {
    crate::{MAX_LINE, Session, failure, serve, workspace},
    moonframe_core::{
        ActionPermission,
        ActionPermission::{Operate, Read},
        Data, Workspace,
    },
    serde_json::{Value, json},
};

fn request(ws: &mut Workspace, permission: ActionPermission, input: &Value) -> Value {
    Session::default().request(ws, permission, input)
}

fn actions(ws: &mut Workspace, owner: &str) -> Value {
    let catalog = request(ws, Operate, &json!({"method":"actions","owner":owner}));
    assert_eq!(catalog["owner"], owner, "{catalog}");
    assert_eq!(catalog["permission"], "operate");
    assert!(catalog["revision"].is_string());
    assert_eq!(catalog.as_object().unwrap().len(), 4);
    for item in catalog["actions"].as_array().unwrap() {
        assert!(item.as_object().unwrap().keys().all(|key| matches!(
            key.as_str(),
            "action" | "id" | "selected" | "disabled" | "supported" | "ambiguous"
        )));
    }
    catalog
}

fn invoke(catalog: &Value, action: &str, id: &str) -> Value {
    json!({"method":"invoke","owner":catalog["owner"],"action":action,"id":id,"revision":catalog["revision"]})
}

fn selected(catalog: &Value, id: &str) -> bool {
    catalog["actions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["id"] == id && item["selected"] == true)
}

#[test]
fn one_explorer_session_checks_authority_and_current_click_before_dispatch() {
    let (_dir, mut ws) = workspace().unwrap();
    let listing = json!({"method":"actions","owner":"explorer"});
    let first = request(&mut ws, Read, &listing);
    assert_eq!(first["permission"], "read");
    let expand = invoke(&first, "explorer.expand", "/sample/src");
    assert_eq!(request(&mut ws, Read, &expand), failure("unauthorized"));
    let mut injected = expand.clone();
    injected["permission"] = json!("operate");
    assert_eq!(
        request(&mut ws, Read, &injected),
        failure("invalid_request")
    );
    assert_eq!(request(&mut ws, Read, &listing), first);
    let ok = json!({"dispatched":true});
    assert_eq!(request(&mut ws, Operate, &expand), ok);
    assert_eq!(request(&mut ws, Operate, &expand), failure("stale"));
    let expanded = actions(&mut ws, "explorer");
    let file = "/sample/src/main.rs";
    let wrong = invoke(&expanded, "explorer.open", file);
    assert_eq!(request(&mut ws, Operate, &wrong), failure("missing"));
    let select = invoke(&expanded, "explorer.select", file);
    assert_eq!(request(&mut ws, Operate, &select), ok);
    let after = actions(&mut ws, "explorer");
    assert!(selected(&after, file));
    assert!(ws.topic("tabs/main/open").is_none());
    let readme = "/sample/readme.md";
    let open = invoke(&after, "explorer.open", readme);
    assert_eq!(request(&mut ws, Operate, &open), ok);
    assert!(selected(&actions(&mut ws, "explorer"), readme));
    assert!(ws.topic("tabs/main/open").is_some());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

#[test]
fn layout_picker_dispatches_its_real_topic_without_returning_it() {
    let (_dir, mut ws) = workspace().unwrap();
    let first = actions(&mut ws, "looks");
    let pick = invoke(&first, "looks.layout", "joined");
    assert_eq!(request(&mut ws, Operate, &pick), json!({"dispatched":true}));
    assert!(selected(&actions(&mut ws, "looks"), "joined"));
    assert_eq!(
        ws.topic("looks").and_then(|topic| topic.get("layout")),
        Some(&Data::from("joined"))
    );
    for query in [
        json!({"method":"actions","owner":"editor"}),
        json!({"method":"state","owner":"looks"}),
        json!({"method":"actions","owner":"looks","source":true}),
    ] {
        assert!(request(&mut ws, Operate, &query)["error"]["code"].is_string());
    }
}

fn query(owner: &str, action: &str, id: &str) -> Value {
    json!({"method":"query","owner":owner,"action":action,"id":id})
}

fn subscribe(query: &Value, snapshot: &Value) -> Value {
    let mut command = query.clone();
    command["method"] = json!("subscribe");
    command["revision"] = snapshot["revision"].clone();
    command
}

#[test]
fn two_real_owners_report_only_changed_targets_in_the_dispatch_reply() {
    let (_dir, mut ws) = workspace().unwrap();
    let mut session = Session::default();
    let file = query("explorer", "explorer.open", "/sample/readme.md");
    let layout = query("looks", "looks.layout", "joined");
    for target in [&file, &layout] {
        let initial = session.request(&mut ws, Operate, target);
        assert_eq!(initial["item"]["selected"], false, "{initial}");
        assert_eq!(initial["item"]["id"], target["id"]);
        assert_eq!(initial["item"]["action"], target["action"]);
        assert_eq!(initial.as_object().unwrap().len(), 4);
        let watch = subscribe(target, &initial);
        let mut expected = initial;
        expected["subscribed"] = json!(true);
        assert_eq!(session.request(&mut ws, Operate, &watch), expected);
        assert_eq!(
            session.request(&mut ws, Operate, &watch),
            failure("already_subscribed")
        );
    }
    for target in [&file, &layout] {
        let current = session.request(&mut ws, Operate, target);
        let mut click = subscribe(target, &current);
        click["method"] = json!("invoke");
        let reply = session.request(&mut ws, Operate, &click);
        let after = session.request(&mut ws, Operate, target);
        assert_eq!(after["item"]["selected"], true, "{after}");
        assert_eq!(reply, json!({"dispatched":true, "changes":[after]}));
        assert_eq!(session.request(&mut ws, Operate, &click), failure("stale"));
    }
    let unsubscribe = json!({"method":"unsubscribe","owner":"explorer"});
    assert_eq!(
        session.request(&mut ws, Operate, &unsubscribe),
        json!({"unsubscribed":true})
    );
    assert_eq!(
        session.request(&mut ws, Operate, &unsubscribe),
        failure("not_subscribed")
    );
    let current = actions(&mut ws, "explorer");
    let expand = invoke(&current, "explorer.expand", "/sample/src");
    assert_eq!(
        session.request(&mut ws, Operate, &expand),
        json!({"dispatched":true})
    );
    let select = invoke(
        &actions(&mut ws, "explorer"),
        "explorer.select",
        "/sample/src/main.rs",
    );
    assert_eq!(
        session.request(&mut ws, Operate, &select),
        json!({"dispatched":true})
    );
    assert!(!selected(
        &actions(&mut ws, "explorer"),
        "/sample/readme.md"
    ));
}

#[test]
fn query_and_subscription_enforce_session_grants_and_reject_extra_fields() {
    let (_dir, mut ws) = workspace().unwrap();
    let mut session = Session::default();
    let layout = query("looks", "looks.layout", "joined");
    let snapshot = session.request(&mut ws, Read, &layout);
    assert_eq!(snapshot["permission"], "read");
    let watch = subscribe(&layout, &snapshot);
    for method in ["query", "subscribe", "unsubscribe"] {
        let denied = json!({"method":method, "owner":"editor"});
        assert_eq!(
            session.request(&mut ws, Read, &denied),
            failure("unauthorized")
        );
    }
    for field in ["source", "namespace", "permission", "state", "msg"] {
        let mut injected = watch.clone();
        injected[field] = json!("operate");
        assert_eq!(
            session.request(&mut ws, Read, &injected),
            failure("invalid_request")
        );
    }
    let missing = query("looks", "looks.layout", "missing");
    assert_eq!(session.request(&mut ws, Read, &missing), failure("missing"));
    assert_eq!(
        session.request(&mut ws, Read, &subscribe(&missing, &snapshot)),
        failure("missing")
    );
    assert_eq!(session.request(&mut ws, Read, &watch)["subscribed"], true);
    let pick = invoke(&snapshot, "looks.layout", "joined");
    assert_eq!(
        session.request(&mut ws, Read, &pick),
        failure("unauthorized")
    );
    assert_eq!(session.request(&mut ws, Read, &layout), snapshot);
}

#[test]
fn persistent_lines_recover_after_oversize_and_expire_a_disappearing_target_once() {
    let (_dir, mut ws) = workspace().unwrap();
    let expand = query("explorer", "explorer.expand", "/sample/src");
    let first = request(&mut ws, Operate, &expand);
    let watch = subscribe(&expand, &first);
    let click = invoke(&first, "explorer.expand", "/sample/src");
    let mut input = vec![b' '; MAX_LINE as usize + 1];
    for command in [
        &click,
        &expand,
        &watch,
        &click,
        &watch,
        &json!({"method":"unsubscribe","owner":"explorer"}),
        &json!({"method":"describe"}),
    ] {
        input.extend_from_slice(command.to_string().as_bytes());
        input.push(b'\n');
    }
    let mut output = Vec::new();
    serve(
        input.as_slice(),
        &mut output,
        &mut ws,
        Operate,
        false,
        Session::default(),
    )
    .unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies[0], failure("line_too_long"));
    assert_eq!(replies[1], first);
    assert_eq!(replies[2]["subscribed"], true);
    let mut ended = failure("missing");
    ended["owner"] = json!("explorer");
    ended["subscribed"] = json!(false);
    assert_eq!(replies[3], json!({"dispatched":true,"changes":[ended]}));
    assert_eq!(replies[4], failure("stale"));
    assert_eq!(replies[5], failure("not_subscribed"));
    assert_eq!(&replies[6..], &[crate::describe(
        Operate,
        &Session::default()
    )]);
}

#[test]
fn inspection_and_operation_are_independent_and_revision_bound() {
    let (_dir, mut ws) = workspace().unwrap();
    let mut req = json!({"method":"explain","owner":"explorer","action":"explorer.expand",
                      "id":"/sample/src","revision":actions(&mut ws,"explorer")["revision"]});
    assert_eq!(
        request(&mut ws, Operate, &req),
        failure("inspection_disabled")
    );
    let mut inspector = Session {
        inspect: true,
        ..Session::default()
    };
    let report = inspector.request(&mut ws, Read, &req);
    assert_eq!(report["observed"]["selected"], false, "{report}");
    assert_eq!(
        report["declared"]["selection"],
        json!({"predicate":"selected_item","selected":false})
    );
    assert_eq!(report["observed"]["module_path"], Value::Null);
    assert!(!report.to_string().contains("/sample"));
    req["private"] = json!(true);
    assert_eq!(
        inspector.request(&mut ws, Read, &req),
        failure("invalid_request")
    );
    req.as_object_mut().unwrap().remove("private");
    req["method"] = json!("invoke");
    assert_eq!(
        inspector.request(&mut ws, Read, &req),
        failure("unauthorized")
    );
    assert_eq!(
        inspector.request(&mut ws, Operate, &req)["dispatched"],
        true
    );
    req["method"] = json!("explain");
    req["action"] = json!("explorer.collapse");
    assert_eq!(inspector.request(&mut ws, Read, &req), failure("stale"));
}

#[test]
fn saved_draw_survives_dispatch_and_failed_replacement_until_released() {
    let (_dir, mut ws) = workspace().unwrap();
    let mut client = Session {
        inspect: true,
        ..Session::default()
    };
    let request = json!({"method":"revision","owner":"explorer"});
    for permission in [Read, Operate] {
        assert_eq!(
            client.request(&mut ws, permission, &request),
            failure("capture_disabled")
        );
    }
    client.captures.enabled = true;
    let revision = client.request(&mut ws, Read, &request)["revision"].clone();
    let first = actions(&mut ws, "explorer");
    assert_eq!(revision, first["revision"]);
    let operation = |name: &str| json!({"method":name,"owner":"explorer","revision":revision});
    let saved = client.request(&mut ws, Read, &operation("capture"));
    assert_eq!(saved["captured"], true, "{saved}");
    assert_eq!(saved["summary"]["version"], 1);
    assert!(!saved.to_string().contains("sample"));
    let replay = operation("replay");
    assert_eq!(
        client.request(&mut ws, Read, &replay),
        json!({"matches":true,"current":true,"revision":revision})
    );
    let click = invoke(&first, "explorer.expand", "/sample/src");
    assert_eq!(
        client.request(&mut ws, Read, &click),
        failure("unauthorized")
    );
    assert_eq!(client.request(&mut ws, Operate, &click)["dispatched"], true);
    assert_eq!(
        client.request(&mut ws, Read, &operation("capture")),
        failure("stale")
    );
    let mut other = operation("release");
    other["owner"] = json!("looks");
    assert_eq!(client.request(&mut ws, Read, &other), failure("stale"));
    assert_eq!(
        client.request(&mut ws, Read, &replay),
        json!({"matches":true,"current":false,"revision":revision})
    );
    assert_eq!(
        client.request(&mut ws, Read, &operation("release")),
        json!({"released":true})
    );
    assert_eq!(
        client.request(&mut ws, Read, &replay),
        failure("no_capture")
    );
}

#[test]
fn capture_an_arbitrary_mount_without_actions_or_provider_processes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    std::fs::write(
        path.join("main.luau"),
        r#"return mod {view=function()
        return ui.mount {"note", id="one", props={label="private label"}}
    end}"#,
    )
    .unwrap();
    std::fs::create_dir_all(path.join("mods/note")).unwrap();
    std::fs::write(
        path.join("mods/note/main.luau"),
        r#"return mod {
        init=function() return {body="private body"} end,
        view=function(s,app,props) return ui.text(props.label .. s.body .. app.privateTopic) end
    }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(path, false);
    ws.set_host("privateTopic", Data::from("private input"));
    let mut client = Session::default();
    client.captures.enabled = true;
    client.captures.owner = Some("note#one".into());
    let ask = json!({"method":"revision","owner":"note#one"});
    assert_eq!(client.request(&mut ws, Operate, &ask), failure("denied"));
    let mut injection = ask.clone();
    injection["inputs"] = json!(["privateTopic"]);
    assert_eq!(
        client.request(&mut ws, Operate, &injection),
        failure("invalid_request")
    );
    client.captures.inputs.push("privateTopic".into());
    assert_eq!(
        client.request(
            &mut ws,
            Operate,
            &json!({"method":"revision","owner":"shell"})
        ),
        failure("unauthorized")
    );
    let token = client.request(&mut ws, Read, &ask);
    assert!(token["revision"].is_string(), "{token}");
    let mut input = json!({"method":"capture","owner":"note#one","revision":token["revision"]});
    let result = client.request(&mut ws, Read, &input);
    assert_eq!(
        result["summary"],
        json!({"version":1,"kind":"module","props":true,"state":true,"reads":1,"inputs":1,"windows":0}),
        "{result}"
    );
    input["method"] = json!("replay");
    let replay = client.request(&mut ws, Read, &input);
    assert_eq!(replay["matches"], true, "{replay}");
    for reply in [result, replay, crate::describe(Read, &client)] {
        assert!(!reply.to_string().contains("private"));
    }
}

#[test]
fn headless_inbox_uses_the_window_component_library_before_first_draw() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../moonframe-app/examples/window_agent");
    let mut ws = crate::open_app(&root, vec![]);
    let mut session = Session::default();
    session.captures.enabled = true;
    session.captures.owner = Some("inbox".into());
    session.inspect = true;
    let profile = crate::describe(Read, &session);
    assert!(
        profile["component_features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "messaging")
    );
    let target = query("inbox", "inbox.open", "2");
    let first = session.request(&mut ws, Read, &target);
    assert_eq!(first["item"]["selected"], false, "{first}");
    let mut injection = target.clone();
    injection["component_features"] = json!(["other"]);
    assert_eq!(
        session.request(&mut ws, Operate, &injection),
        failure("invalid_request")
    );
    let operation =
        |method: &str| json!({"method":method,"owner":"inbox","revision":first["revision"]});
    let captured = session.request(&mut ws, Read, &operation("capture"));
    assert_eq!(captured["captured"], true, "{captured}");
    let click = invoke(&first, "inbox.open", "2");
    assert_eq!(
        session.request(&mut ws, Read, &click),
        failure("unauthorized")
    );
    let watch = subscribe(&target, &first);
    assert_eq!(
        session.request(&mut ws, Operate, &watch)["subscribed"],
        true
    );
    let reply = session.request(&mut ws, Operate, &click);
    assert_eq!(reply["changes"][0]["item"]["selected"], true, "{reply}");
    assert_eq!(session.request(&mut ws, Operate, &click), failure("stale"));
    let mut explain = target.clone();
    explain["method"] = json!("explain");
    explain["revision"] = first["revision"].clone();
    assert_eq!(session.request(&mut ws, Read, &explain), failure("stale"));
    explain["revision"] = reply["changes"][0]["revision"].clone();
    let report = session.request(&mut ws, Read, &explain);
    assert_eq!(
        report["declared"]["selection"],
        json!({"predicate":"open_item","selected":true}),
        "{report}"
    );
    assert_eq!(report["observed"]["selected"], true);
    let replay = session.request(&mut ws, Operate, &operation("replay"));
    assert_eq!(
        replay,
        json!({"matches": true,"current":false,"revision":first["revision"]})
    );
}

#[test]
fn projection_matches_the_private_window_protocol_on_the_same_draw() {
    use {
        moonframe_core::CaptureGrant,
        moonframe_providers::window_agent::WindowAgent,
        std::{
            sync::{Arc, mpsc},
            thread,
            time::Duration,
        },
    };

    let (_dir, mut ws) = workspace().unwrap();
    let catalog = request(
        &mut ws,
        Read,
        &json!({"method":"actions","owner":"explorer"}),
    );
    let projection =
        json!({"method":"projection","owner":"explorer","revision":catalog["revision"]});
    let requests = [
        json!({"method":"describe"}),
        projection,
        json!({"method":"projection","owner":"editor","revision":catalog["revision"]}),
    ];
    let mut lines = String::new();
    for input in &requests {
        lines.push_str(&input.to_string());
        lines.push('\n');
    }
    let replies = |output: Vec<u8>| {
        String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    let mut output = Vec::new();
    serve(
        lines.as_bytes(),
        &mut output,
        &mut ws,
        Read,
        false,
        Session::default(),
    )
    .unwrap();
    let headless = replies(output);

    let (agent, client) = WindowAgent::new(CaptureGrant {
        owner: "explorer",
        inputs: &["files"],
    });
    let mut agent = agent.with_actions(Read);
    let (wake, events) = mpsc::channel();
    agent.install(
        &mut ws,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    );
    ws.finish_capture_pick(|_| Some("explorer".into()));
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        client.serve(lines.as_bytes(), &mut output).unwrap();
        output
    });
    for _ in &requests {
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!agent.drain_live(&mut ws));
    }
    let window = replies(worker.join().unwrap());
    for description in [&headless[0], &window[0]] {
        assert!(
            description["requests"]
                .as_array()
                .unwrap()
                .contains(&json!({"method":"projection","owner":"string","revision":"string"}))
        );
        assert_eq!(description["projection"]["permission"], "read");
    }
    assert_eq!(headless[0]["projection"], window[0]["projection"]);
    assert_eq!(headless[1], window[1]);
    let reply = &headless[1];
    assert_eq!(reply["version"], 1, "{reply}");
    assert_eq!(reply["coverage"], "built");
    assert_eq!(reply["permission"], "read");
    assert_eq!(reply["owner"], catalog["owner"]);
    assert_eq!(reply["revision"], catalog["revision"]);
    let schema = &headless[0]["projection"]["schema"];
    let check_keys = |value: &Value, schema: &Value| {
        let fields = value.as_object().unwrap();
        let required = schema["required"].as_array().unwrap();
        assert_eq!(fields.len(), required.len());
        for key in fields.keys() {
            assert!(required.contains(&json!(key)), "{key}");
            assert!(schema["properties"].get(key).is_some(), "{key}");
        }
    };
    check_keys(reply, schema);
    let items = reply["actions"].as_array().unwrap();
    assert!(!items.is_empty());
    for item in items {
        check_keys(item, &schema["properties"]["actions"]["items"]);
        assert!(item["role"].is_string());
        assert_eq!(
            item["available"],
            item["supported"] == true && item["disabled"] == false && item["ambiguous"] == false
        );
    }
    assert_eq!(headless[2], failure("unauthorized"));
    assert_eq!(window[2], json!({"error":{"code":"unauthorized"}}));
}

#[test]
fn projection_rejects_extra_authority_and_expires_after_dispatch() {
    let (_dir, mut ws) = workspace().unwrap();
    let first = actions(&mut ws, "explorer");
    let project = json!({"method":"projection","owner":"explorer","revision":first["revision"]});
    for invalid in [
        json!({"method":"projection","owner":"explorer"}),
        json!({"method":"projection","owner":"explorer","revision":1}),
        json!({"method":"projection","owner":"explorer","revision":first["revision"],"source":"true"}),
        json!({"method":"projection","owner":"explorer","revision":first["revision"],"permission":"operate"}),
    ] {
        assert_eq!(request(&mut ws, Read, &invalid), failure("invalid_request"));
    }
    let click = invoke(&first, "explorer.expand", "/sample/src");
    assert_eq!(request(&mut ws, Read, &click), failure("unauthorized"));
    assert_eq!(request(&mut ws, Operate, &project)["permission"], "operate");
    assert_eq!(request(&mut ws, Operate, &click)["dispatched"], true);
    assert_eq!(request(&mut ws, Read, &project), failure("stale"));
}
