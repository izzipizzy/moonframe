use {
    crate::tests::{folder, open, settle, shows},
    rune::accesskit::{Action, Role},
};

#[test]
fn disabled_button_keeps_role_and_rejects_accessibility_click() {
    let dir = folder(
        r#"
return mod {
    init = function() return { count = 0 } end,
    update = function(state, msg)
        state.count += if msg == "blocked" then 100 else 1
    end,
    view = function(state)
        return ui.column {
            ui.button { "Blocked sample", disabled = true, msg = "blocked" },
            ui.button { "Allowed sample", msg = "allowed" },
            ui.text("Received " .. state.count),
        }
    end,
}
"#,
    );
    let mut window = open(dir.path());
    let tree = window.accessibility_tree();
    for (label, disabled) in [("Blocked sample", true), ("Allowed sample", false)] {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .expect("button label");
        assert_eq!(node.role(), Role::Button, "{label}");
        assert_eq!(node.is_disabled(), disabled);
        assert_eq!(node.supports_action(Action::Click), !disabled);
        let key = node.author_id().expect("stable button key");
        assert_eq!(
            window.accessibility_action(key, Action::Click, None),
            !disabled
        );
        settle(&mut window);
        assert!(shows(
            &window,
            if disabled {
                "Received 0"
            } else {
                "Received 1"
            }
        ));
    }
}
