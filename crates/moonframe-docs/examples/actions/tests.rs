use {
    crate::{failure, request, workspace},
    moonframe_core::{
        ActionPermission::{Operate, Read},
        Data, Workspace,
    },
    serde_json::{Value, json},
};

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
