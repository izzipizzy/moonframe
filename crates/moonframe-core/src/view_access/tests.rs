use {
    crate::{
        ActionError, ActionPermission, ActionScope, Data, ListWindow, SHELL, SemanticAction,
        Workspace,
    },
    std::fs,
};

const OPERATE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn shell(source: &str) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.luau"), source).unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn pick(id: &str) -> SemanticAction {
    SemanticAction {
        action: "pick".into(),
        id: id.into(),
    }
}

#[test]
fn rejection_never_dispatches_or_discloses_the_control_payload() {
    let (_dir, mut ws) = shell(
        r#"
        return mod {
            init=function() return {secret="state-secret"} end,
            update=function(state) state.changed=true end,
            view=function(state)
                local function button(id, disabled)
                    return ui.button { "label-secret", disabled=disabled, msg="message-secret",
                        semantic={action="pick",id=id} }
                end
                return ui.column {
                    button("once",false), button("twice",false), button("twice",true),
                    button("locked",true),
                    ui.button {"Copy", copy="clipboard-secret", semantic={action="pick",id="copy"}},
                    ui.button {"Send", to="other", msg="remote-secret", semantic={action="pick",id="send"}},
                    ui.input {value=state.secret,change="edit"},
                }
            end
        }
    "#,
    );
    let read = ActionScope {
        permission: ActionPermission::Read,
        ..OPERATE
    };
    let catalog = ws.view_actions(SHELL, read).unwrap();
    let output = format!("{:?}", catalog.data());
    for private in ["secret", "main.luau", "source", "state", "msg", "value"] {
        assert!(!output.contains(private), "{output}");
    }
    let rev = &catalog.revision;
    assert_eq!(
        ws.invoke_action(SHELL, read, &pick("once"), rev),
        Err(ActionError::Unauthorized)
    );
    let restricted = ActionScope {
        namespace: Some("mini"),
        ..OPERATE
    };
    assert!(restricted.reaches("mini:page#2"));
    assert!(!restricted.reaches("minix:page"));
    assert_eq!(
        ws.view_actions(SHELL, restricted),
        Err(ActionError::Unauthorized)
    );
    assert_eq!(
        ws.invoke_action(SHELL, restricted, &pick("once"), rev),
        Err(ActionError::Unauthorized)
    );
    for (id, expected) in [
        ("twice", ActionError::Ambiguous),
        ("locked", ActionError::Disabled),
        ("unknown", ActionError::Missing),
        ("copy", ActionError::Unsupported),
        ("send", ActionError::Unsupported),
    ] {
        assert_eq!(
            ws.invoke_action(SHELL, OPERATE, &pick(id), rev),
            Err(expected)
        );
    }
    assert_eq!(ws.view_actions(SHELL, read).unwrap(), catalog);
    assert_eq!(
        ws.slot(SHELL)
            .unwrap()
            .state()
            .unwrap()
            .unwrap()
            .get("changed"),
        None
    );
}

#[test]
fn same_name_new_lifetime_and_same_target_after_row_refill_are_stale() {
    let (dir, mut ws) = shell(
        r#"return mod {view=function()
        return ui.list {id="rows",count=500,row_height=20,row=function(i)
            return ui.row {msg=i,semantic={action="pick",id=tostring(i)}}
        end}
    end}"#,
    );
    let revision = ws.view_actions(SHELL, OPERATE).unwrap().revision;
    let mut other = Workspace::open(dir.path(), false);
    assert_eq!(
        other.invoke_action(SHELL, OPERATE, &pick("1"), &revision),
        Err(ActionError::Stale)
    );
    let draws = ws.views_run();
    for start in [200, 0] {
        assert!(ws.set_list_window(SHELL, "rows", ListWindow { start, len: 20 }));
    }
    assert_eq!(ws.views_run(), draws);
    assert_eq!(
        ws.invoke_action(SHELL, OPERATE, &pick("1"), &revision),
        Err(ActionError::Stale)
    );
    ws.set_host("unrelated", Data::Bool(true));
    let current = ws.view_actions(SHELL, OPERATE).unwrap();
    assert!(current.actions.iter().any(|item| item.target == pick("1")));
    assert_ne!(current.revision, revision);
}

#[test]
fn discovery_stops_at_mounts_and_remounting_the_same_owner_expires_its_revision() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("mods/page")).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {view=function(_, app)
        if app.hidden then return ui.text "Hidden" end
        return ui.mount {"page", id="one"}
    end}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("mods/page/main.luau"),
        r#"return mod {view=function()
        return ui.button {"Go", msg="go", semantic={action="pick", id="same"}}
    end}"#,
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.view_actions(SHELL, OPERATE).unwrap().actions.is_empty());
    let owner = "page#one";
    let first = ws.view_actions(owner, OPERATE).unwrap();
    assert!(first.actions.iter().any(|item| item.target == pick("same")));
    ws.set_host("hidden", Data::Bool(true));
    assert_eq!(ws.view_actions(owner, OPERATE), Err(ActionError::Missing));
    ws.set_host("hidden", Data::Bool(false));
    assert_eq!(
        ws.view_actions(owner, OPERATE).unwrap().actions,
        first.actions
    );
    assert_eq!(
        ws.invoke_action(owner, OPERATE, &pick("same"), &first.revision),
        Err(ActionError::Stale)
    );
}

#[test]
fn incomplete_discovery_fails_closed() {
    let (_dir, ws) = shell(
        r#"return mod {view=function()
        local nodes = { ui.button {"Go", msg="go", semantic={action="pick", id="same"}} }
        for _=1,50 do table.insert(nodes, ui.text(string.rep("x", 3500))) end
        return ui.column(nodes)
    end}"#,
    );
    assert_eq!(ws.view_actions(SHELL, OPERATE), Err(ActionError::Truncated));
}
