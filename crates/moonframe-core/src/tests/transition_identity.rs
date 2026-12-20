//! Compare two successive checked Luau trees. Core supplies identity and
//! style endpoints. The half-time sample is a reference for host painters.

use {
    crate::{
        Acting, Action, Data, List, ListWindow, Node, Paint, Part, RowTransitionKey,
        SemanticAction, Token, ViewAct, Workspace,
        tests::{app, write},
    },
    std::collections::HashMap,
};

const PAGE: &str = r#"
return mod { view = function(_, app)
    local page = app.page or { ids = "abcdefgh", hot = "de" }
    local ids = page.ids
    local hot = page.hot
    local keyed = app.keyed
    local reverse = page.reverse
    return ui.list { id = "rows", count = #ids, row_height = 48, row = function(i)
        local id = string.sub(ids, i, i)
        local on = string.find(hot, id) ~= nil
        local avatar = ui.row { key = "avatar", class = if on then "hot" else "cold",
            semantic = { action = "inspect", id = id }, msg = `inspect-{id}-{i}` }
        local badge = ui.row { key = "badge", class = if on then "cold" else "hot" }
        return ui.row { key = if keyed then id else nil,
            semantic = { action = "open", id = id }, msg = `open-{id}-{i}`,
            if reverse then badge else avatar,
            if reverse then avatar else badge,
            ui.input { id = `edit-{id}`, placeholder = `Edit {id}`, focus = id == "e",
                submit = `save-{id}-{i}` },
        }
    end }
end }
"#;

fn rows(ws: &Workspace) -> &List {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    ws.list("page", "rows").unwrap()
}

fn click(ws: &Workspace, action: &str, id: &str) -> Result<Acting, String> {
    let reference = SemanticAction {
        action: action.into(),
        id: id.into(),
    }
    .reference("page");
    ws.view_act("page", &|_| true, &reference, &ViewAct::Click)
}

fn colors<'a>(ws: &Workspace, list: &'a List) -> HashMap<(RowTransitionKey<'a>, &'a str), f32> {
    let mut colors = HashMap::new();
    let rules = ws.slot("page").unwrap().rules();
    for (key, row) in list.transition_keys().zip(&list.rows) {
        let Node::Stack(row) = row else {
            panic!("expected row")
        };
        for child in &row.children[..2] {
            let Node::Stack(child) = child else {
                panic!("expected colored child")
            };
            let style = ws
                .stylesheet()
                .resolve(Part::Row, &child.look, false, rules)
                .base;
            let background = style.background.unwrap();
            assert_eq!(background.paint, Paint::Token(Token::Accent));
            assert_eq!(style.transition.unwrap().curve.at(0.5), 0.5);
            let path = (key.unwrap(), child.key.as_deref().unwrap());
            assert!(colors.insert(path, background.alpha).is_none());
        }
    }
    colors
}

fn check(ws: &Workspace, previous: &List, expected: &[(&str, f32)]) {
    let list = rows(ws);
    let before = colors(ws, previous);
    let after = colors(ws, list);
    assert_eq!(list.rows.len(), expected.len());
    let draft = |owner: &str, id: &str| (owner == "page" && id == "edit-e").then(|| "draft".into());
    let tree = ws.view_tree("page", &|_| true, &draft).unwrap();
    let old_keys: Vec<_> = previous.transition_keys().collect();
    for (offset, (&(id, alpha), key)) in expected.iter().zip(list.transition_keys()).enumerate() {
        let row = &list.rows[offset];
        assert_eq!(row.semantic_action().unwrap().id, id);
        // Equal endpoint colors can conceal a swap. Check the predecessor
        // independently, using the fixture's source IDs.
        assert_eq!(
            old_keys.iter().position(|old| *old == key),
            previous
                .rows
                .iter()
                .position(|old| old.semantic_action().unwrap().id == id),
            "predecessor of {id}"
        );
        let position = list.start + offset + 1;
        for (child, target) in [("avatar", alpha), ("badge", 1.0 - alpha)] {
            let path = (key.unwrap(), child);
            let end = after[&path];
            let start = before.get(&path).copied().unwrap_or(end);
            assert_eq!((start + end) / 2.0, target, "{id}/{child}");
        }
        for action in ["open", "inspect"] {
            assert_eq!(click(ws, action, id).unwrap(), Acting::Send {
                owner: "page".into(),
                action: Action::Send {
                    to: None,
                    msg: Data::from(format!("{action}-{id}-{position}")),
                },
            });
        }
        let Node::Stack(stack) = row else {
            panic!("expected row")
        };
        let Node::Input(field) = &stack.children[2] else {
            panic!("expected field")
        };
        assert_eq!(field.focus, id == "e");
        assert_eq!(field.id, Some(format!("edit-{id}")));
        let current = tree
            .nodes
            .iter()
            .find(|node| node.name == format!("Edit {id}"))
            .unwrap();
        assert_eq!(
            current.value.as_deref(),
            Some(if id == "e" {
                "draft"
            } else {
                ""
            })
        );
        assert_eq!(
            ws.view_act(
                "page",
                &|_| true,
                &current.reference,
                &ViewAct::Press("enter".into())
            )
            .unwrap(),
            Acting::FieldKey {
                owner: "page".into(),
                id: Some(format!("edit-{id}")),
                to: None,
                msg: Some(Data::from(format!("save-{id}-{position}"))),
                browser: None,
                value: String::new(),
            }
        );
    }
}

#[test]
fn row_and_descendant_motion_follow_items_across_window_and_data_changes() {
    let dir = app(&[("page", PAGE)]);
    write(
        dir.path(),
        "style.luau",
        r#"return style { rules = {
        [".cold"] = { background = "accent/25", transition = "fade 100ms linear" },
        [".hot"] = { background = "accent/75", transition = "fade 100ms linear" },
    } }"#,
    );
    for keyed in [false, true] {
        let mut ws = Workspace::open(dir.path(), false);
        ws.set_host("keyed", Data::Bool(keyed));
        assert!(ws.set_list_window("page", "rows", ListWindow { start: 0, len: 3 }));
        let first = rows(&ws).clone();
        for (row, key) in first.rows.iter().zip(first.transition_keys()) {
            let action = row.semantic_action().unwrap();
            let expected = if keyed {
                RowTransitionKey::Explicit {
                    key: &action.id,
                    semantic: Some(action),
                }
            } else {
                RowTransitionKey::Semantic(action)
            };
            assert_eq!(key, Some(expected));
        }
        assert!(ws.set_list_window("page", "rows", ListWindow { start: 3, len: 3 }));
        // No overlap. Even the focused field's slot used to belong to b.
        check(&ws, &first, &[("d", 0.75), ("e", 0.75), ("f", 0.25)]);
        assert!(click(&ws, "inspect", "b").is_err());

        let jumped = rows(&ws).clone();
        let page = |ids: &str, hot: &str| {
            Data::map([
                ("ids", Data::from(ids)),
                ("hot", Data::from(hot)),
                ("reverse", Data::Bool(true)),
            ])
        };
        ws.set_host("page", page("xabcdefgh", "e"));
        check(&ws, &jumped, &[("c", 0.25), ("d", 0.5), ("e", 0.75)]);

        let prepended = rows(&ws).clone();
        ws.set_host("page", page("xabecdfgh", "c"));
        check(&ws, &prepended, &[("e", 0.5), ("c", 0.5), ("d", 0.25)]);

        // e disappears. f returns hot after missing two windows, with no
        // remaining claim on its old cold endpoint.
        let reordered = rows(&ws).clone();
        ws.set_host("page", page("xabcdfgh", "cf"));
        check(&ws, &reordered, &[("c", 0.75), ("d", 0.25), ("f", 0.75)]);
        for action in ["open", "inspect"] {
            assert!(click(&ws, action, "e").is_err());
        }
    }
}

#[test]
fn only_unambiguous_siblings_can_own_motion() {
    let dir = app(&[(
        "page",
        r#"
return mod { view = function()
    return ui.list { id = "rows", count = 7, row_height = 32, row = function(i)
        if i == 1 then
            return ui.row { ui.row { key = "child", msg = i, semantic = { action = "inspect", id = "child" } } }
        end
        if i == 2 then return ui.row { key = "same" } end
        if i == 3 or i == 7 then
            return ui.row { key = "dup", msg = i, semantic = { action = "open", id = tostring(i) } }
        end
        return ui.row { msg = i, semantic = { action = if i == 5 then "edit" else "open", id = "same" } }
    end }
end }
"#,
    )]);
    let ws = Workspace::open(dir.path(), false);
    let list = rows(&ws);
    let keys: Vec<_> = list.transition_keys().collect();
    assert_eq!(keys.len(), list.rows.len());
    assert_eq!(keys[0], None);
    assert_eq!(
        keys[1],
        Some(RowTransitionKey::Explicit {
            key: "same",
            semantic: None
        })
    );
    for offset in [2, 3, 5, 6] {
        assert_eq!(keys[offset], None, "duplicate at {offset}");
        // A host taking just this row must still see the ambiguity.
        assert_eq!(list.transition_keys().nth(offset), Some(None));
    }
    assert_eq!(
        keys[4],
        Some(RowTransitionKey::Semantic(&SemanticAction {
            action: "edit".into(),
            id: "same".into(),
        }))
    );
    assert!(click(&ws, "open", "same").is_err());
    assert!(click(&ws, "edit", "same").is_ok());
}

#[test]
fn a_retained_explicit_key_cannot_mask_a_new_target() {
    let dir = app(&[(
        "page",
        r#"
return mod { view = function(_, app)
    local id = app.target or "a"
    local action = app.action or "open"
    return ui.list { id = "rows", count = 1, row_height = 24, row = function()
        return ui.row { key = "fixed", semantic = { action = action, id = id }, msg = id }
    end }
end }
"#,
    )]);
    let mut ws = Workspace::open(dir.path(), false);
    let original = rows(&ws).clone();
    ws.set_host("target", Data::from("b"));
    let changed = rows(&ws).clone();
    ws.set_host("action", Data::from("edit"));
    let edited = rows(&ws);
    assert_eq!(original.row_anchor(0), changed.row_anchor(0));
    fn key(list: &List) -> RowTransitionKey<'_> {
        list.transition_keys().next().unwrap().unwrap()
    }
    assert_ne!(key(&original), key(&changed));
    assert_ne!(key(&changed), key(edited));
    assert!(click(&ws, "open", "a").is_err());
    assert!(click(&ws, "open", "b").is_err());
    assert!(click(&ws, "edit", "b").is_ok());
}
