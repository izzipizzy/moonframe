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
        false,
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
    assert_eq!(&replies[6..], &[crate::describe(Operate, false)]);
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
