use {
    crate::{
        Acting, Action, ActionEffect, ActionError, AvailabilityReason, Data, Node, SHELL, ViewAct,
        Workspace,
        view_access::tests::{OPERATE, pick, shell},
    },
    std::fs,
};

const ROW: &str = r#"
local pick = ui.declare_action {
    action = "pick", id = "theme", effects = { "send" },
    available = function(state)
        if state.calls == 0 then return true, "available" end
        return false, "unavailable"
    end,
}
local control = table.freeze(ui.row { selected = true, ui.text "Private label" })
return mod {
    init = function() return { calls = 0 } end,
    update = function(state, msg)
        state.calls += 1
        state.matched = pick.matches(msg)
    end,
    view = function(state)
        local row = pick.row(state, control)
        assert(control.msg == nil and control.semantic == nil)
        assert(row.semantic == pick.target)
        assert(row.msg == (if state.calls == 0 then pick.target else nil))
        return ui.column { msg = "parent", row }
    end,
}
"#;

#[test]
fn one_local_click_then_disabled_even_inside_another_click_target() {
    let (_dir, mut ws) = shell(ROW);
    let target = pick("theme");
    let before = ws.query_action(SHELL, OPERATE, &target).unwrap();
    assert!(before.item.supported && !before.item.disabled);
    let reference = target.reference(SHELL);
    assert_eq!(
        ws.view_act(SHELL, &|_| true, &reference, &ViewAct::Click),
        Ok(Acting::Send {
            owner: SHELL.into(),
            action: Action::Send {
                to: None,
                msg: Data::map([("action", "pick".into()), ("id", "theme".into())]),
            },
        })
    );
    ws.invoke_action(SHELL, OPERATE, &target, &before.revision)
        .unwrap();
    let after = ws.query_action(SHELL, OPERATE, &target).unwrap();
    assert!(after.item.selected && after.item.disabled && !after.item.supported);
    let public = format!("{:?}", after.data());
    for private in ["Private label", "unavailable", "send", "declaration"] {
        assert!(!public.contains(private), "{public}");
    }
    let tree = ws.view_tree(SHELL, &|_| true, &|_, _| None).unwrap();
    let listed = tree
        .nodes
        .iter()
        .find(|node| node.reference == reference)
        .unwrap();
    assert_eq!(
        (listed.role, listed.name.as_str()),
        ("button", "Private label")
    );
    assert!(listed.disabled && !listed.local_message);
    assert!(!tree.nodes.iter().any(|node| node.role == "text"));
    let Some(Node::Stack(parent)) = ws.slot(SHELL).unwrap().view() else {
        panic!("expected column")
    };
    let Node::Stack(row) = &parent.children[0] else {
        panic!("expected row")
    };
    assert!(!row.clickable() && row.action.is_none());
    let declaration = row.extras.declaration.as_ref().unwrap();
    assert!(!declaration.enabled);
    assert_eq!(declaration.reason, AvailabilityReason::Unavailable);
    assert_eq!(declaration.effects, [ActionEffect::Send]);
    for (path, act) in [
        (reference.as_str(), ViewAct::Click),
        ("e0", ViewAct::Click),
        ("e0.0", ViewAct::Click),
        ("e", ViewAct::Select("Private label".into())),
    ] {
        assert_eq!(
            ws.view_act(SHELL, &|_| true, path, &act),
            Err("it is disabled".into())
        );
    }
    assert_eq!(
        ws.invoke_action(SHELL, OPERATE, &target, &before.revision),
        Err(ActionError::Stale)
    );
    assert_eq!(
        ws.invoke_action(SHELL, OPERATE, &target, &after.revision),
        Err(ActionError::Disabled)
    );
    let state = ws.slot(SHELL).unwrap().state().unwrap().unwrap();
    assert_eq!(state.get("calls").and_then(Data::as_i64), Some(1));
    assert_eq!(state.get("matched"), Some(&Data::Bool(true)));
}

#[test]
fn disabled_row_activation_does_not_trigger_the_dialog_default() {
    let (_dir, ws) = shell(
        r#"
        local pick = ui.declare_action {
            action = "pick", id = "theme", effects = {"send"},
            available = function() return false, "unavailable" end,
        }
        return mod { view = function()
            return ui.overlay { open = true, keys = { enter = "confirm" }, dismiss = "close",
                content = pick.row(nil, ui.row { ui.text "Theme" }) }
        end }
    "#,
    );
    let target = pick("theme").reference(SHELL);
    let press = |key: &str| ws.view_act(SHELL, &|_| true, &target, &ViewAct::Press(key.into()));
    for key in ["enter", "space"] {
        assert_eq!(press(key), Err("it is disabled".into()));
    }
    assert_eq!(
        press("escape"),
        Ok(Acting::Send {
            owner: SHELL.into(),
            action: Action::Send {
                to: None,
                msg: Data::from("close")
            },
        })
    );
}

#[test]
fn ordinary_semantic_rows_keep_their_private_payload_and_untyped_binding() {
    let (_dir, mut ws) = shell(
        r#"
        return mod {
            init = function() return {} end,
            update = function(state, msg) state.last = msg end,
            view = function()
                return ui.column {
                    ui.row { semantic = {action="pick",id="old"}, msg={secret=42} },
                    ui.action("pick", "bound", ui.row {}),
                }
            end,
        }
    "#,
    );
    for (id, msg) in [
        ("old", Data::map([("secret", Data::Integer(42))])),
        (
            "bound",
            Data::map([("action", "pick".into()), ("id", "bound".into())]),
        ),
    ] {
        let catalog = ws.view_actions(SHELL, OPERATE).unwrap();
        assert!(!format!("{:?}", catalog.data()).contains("secret"));
        ws.invoke_action(SHELL, OPERATE, &pick(id), &catalog.revision)
            .unwrap();
        let state = ws.slot(SHELL).unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("last"), Some(&msg));
    }
}

#[test]
fn invalid_row_bindings_fail_before_dispatch() {
    for (change, expected) in [
        ("row.semantic = nil", "semantic row"),
        ("row.type = 'column'", "semantic row"),
        ("row.msg = nil", "send its semantic target"),
        (
            "row.msg = {action='pick',id='other'}",
            "send its semantic target",
        ),
        (
            "row.msg = {action='pick',id='theme',extra=true}",
            "send its semantic target",
        ),
        ("row.to = 'parent'", "another click"),
        ("row.copy = 'copy'", "another click"),
        ("row.held = true", "another click"),
        ("row.pointer = 'press'", "another click"),
        ("row.context = 'other'", "another click"),
        ("row.drag = true", "another click"),
        (
            "row = pick.row({calls=1}, control) row.keys = { enter = pick.target }",
            "bind shortcuts",
        ),
        (
            "row = pick.row({calls=1}, control) row.window = 'other'",
            "disabled row",
        ),
        ("row.declaration.reason = 'unavailable'", "conflicts"),
        ("row.declaration.reason = 'private'", "reason"),
        ("row.declaration.effects = {'send','send'}", "distinct"),
        (
            "row = pick.row({calls=1}, control) row.msg = pick.target",
            "disabled row",
        ),
        (
            "row = pick.row({calls=1}, control) row.copy = 'x'",
            "another click",
        ),
        ("row = pick.row(state, ui.button 'wrong')", "need a row"),
        (
            "row = pick.row(state, ui.row {msg='x'})",
            "without another click",
        ),
        ("row = ui.row {semantic = pick.target}", "needs a click"),
    ] {
        let source = ROW.replace(
            "return ui.column",
            &format!("{change}\n        return ui.column"),
        );
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("main.luau"), source).unwrap();
        let ws = Workspace::open(dir.path(), false);
        let slot = ws.slot(SHELL).unwrap();
        let problems = format!("{:?} {:?}", slot.error(), slot.broken());
        assert!(problems.contains(expected), "{change}: {problems}");
        // A broken child can leave a valid parent and an empty catalog.
        assert!(
            matches!(
                ws.query_action(SHELL, OPERATE, &pick("theme")),
                Err(ActionError::Missing | ActionError::Stale)
            ),
            "{change}"
        );
    }
}
