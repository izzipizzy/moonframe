//! Run the shipped component under the real demo and a parent that keeps
//! the palette open and counts every receipt, including accidental repeats.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{
        Acting, Action, ActionError, ActionPermission, ActionScope, Data, Input, SemanticAction,
        ViewAct, ViewTree, Workspace,
    },
    std::{fs, path::Path},
};

const OWNER: &str = "palette/command-palette#demo";
const OPERATE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};
const DEMO: &str = include_str!("../../../app/components/demos/command-palette.luau");
const COUNTING: &str = r#"
local palette = use "command-palette"
return mod {
    init = function() return { receipts = 0, mode = "initial" } end,
    update = function(state, msg)
        if type(msg) == "string" then
            state.mode = msg
        else
            state.receipts += 1
            state.last = msg.chosen
        end
    end,
    view = function(state)
        local mode = state.mode
        local private = { id = "secret", label = "Confidential" }
        local public = { id = "theme", label = "Appearance", action = "demo.choose",
            disabled = mode == "disabled" }
        local commands = { private, public }
        if mode == "reorder" then commands = { public, private }
        elseif mode == "removed" then commands = { private }
        elseif mode == "rename" then public.action = "demo.other"
        elseif mode == "private" then public.action = nil
        elseif mode == "duplicate" or mode == "collision" then
            table.insert(commands, { id = "theme", label = "Duplicate",
                action = if mode == "duplicate" then "demo.choose" else nil })
        end
        return palette { id = "demo", open = mode ~= "closed", dismiss = "closed",
            commands = commands, event = "chosen" }
    end,
}
"#;

fn open(source: &str) -> (tempfile::TempDir, Workspace) {
    open_component(
        source,
        include_str!("../../../app/components/command-palette.luau"),
    )
}

fn open_component(source: &str, component: &str) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("mods/palette")).unwrap();
    fs::write(root.join("mods/palette/main.luau"), source).unwrap();
    fs::write(
        root.join("main.luau"),
        r#"return mod { view = function() return ui.mount "palette" end }"#,
    )
    .unwrap();
    fs::create_dir(root.join("components")).unwrap();
    let components = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/components");
    fs::write(root.join("components/command-palette.luau"), component).unwrap();
    for name in ["kbd", "key-hints", "segmented"] {
        let file = format!("{name}.luau");
        fs::copy(components.join(&file), root.join("components").join(&file)).unwrap();
    }
    let ws = Workspace::open_for_window(root, false, None, Default::default());
    healthy(&ws);
    (dir, ws)
}

fn healthy(ws: &Workspace) {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
}

fn target(id: &str) -> SemanticAction {
    SemanticAction {
        action: "demo.choose".into(),
        id: id.into(),
    }
}

fn tree(ws: &Workspace) -> ViewTree {
    healthy(ws);
    ws.view_tree(OWNER, &|_| true, &|_, _| None).unwrap()
}

fn parent(ws: &Workspace) -> Data {
    healthy(ws);
    ws.slot("palette").unwrap().state().unwrap().unwrap()
}

fn receipts(ws: &Workspace, count: i64, last: Option<&str>) {
    let state = parent(ws);
    assert_eq!(
        state.get("receipts").unwrap().as_i64(),
        Some(count),
        "{state:?}"
    );
    assert_eq!(state.get("last").cloned(), last.map(Data::from));
}

fn field(ws: &Workspace, act: ViewAct) -> Data {
    let view = tree(ws);
    let input = view.nodes.iter().find(|n| n.role == "textbox").unwrap();
    match ws
        .view_act(OWNER, &|_| true, &input.reference, &act)
        .unwrap()
    {
        Acting::Fill {
            change: Some(msg),
            text,
            ..
        }
        | Acting::FieldKey {
            msg: Some(msg),
            value: text,
            ..
        } => Input::message(&msg, &text),
        Acting::Send {
            owner,
            action: Action::Send { to: None, msg },
        } if owner == OWNER => msg,
        other => panic!("unexpected field action {other:?}"),
    }
}

fn press(ws: &mut Workspace, key: &str) {
    ws.send(OWNER, OWNER, field(ws, ViewAct::Press(key.into())));
    healthy(ws);
}

fn filter(ws: &mut Workspace, query: &str) {
    ws.send(OWNER, OWNER, field(ws, ViewAct::Fill(query.into())));
    healthy(ws);
}

fn click(ws: &Workspace, label: &str) -> Action {
    let view = tree(ws);
    let node = view
        .nodes
        .iter()
        .find(|n| n.name == label)
        .unwrap_or_else(|| panic!("{}", view.lines()));
    let Acting::Send { owner, action } = ws
        .view_act(OWNER, &|_| true, &node.reference, &ViewAct::Click)
        .unwrap()
    else {
        panic!("expected a local click");
    };
    assert_eq!(owner, OWNER);
    action
}

#[test]
fn demo_only_publishes_opted_in_ids_and_keeps_the_visible_reason_local() {
    let (_dir, mut ws) = open(DEMO);
    assert!(
        ws.view_actions("palette", OPERATE)
            .unwrap()
            .actions
            .is_empty()
    );
    let catalog = ws.view_actions(OWNER, OPERATE).unwrap();
    let ids: Vec<_> = catalog
        .actions
        .iter()
        .map(|row| row.target.clone())
        .collect();
    assert_eq!(ids, [target("theme"), target("reload")]);
    let public = format!("{:?}", catalog.data());
    for hidden in [
        "branch",
        "publish remote",
        "Save changes first",
        "Toggle light",
        "cmd-r",
    ] {
        assert!(!public.contains(hidden), "{public}");
    }
    for look in ["spotlight", "cards", "compact", "classic"] {
        ws.send("palette", "palette", Data::map([("select", look.into())]));
        assert!(tree(&ws).lines().contains("Save changes first"));
    }
    filter(&mut ws, "reload");
    let reload = target("reload");
    assert!(
        ws.view_act(OWNER, &|_| true, &reload.reference(OWNER), &ViewAct::Click)
            .is_err()
    );
    let revision = ws.view_actions(OWNER, OPERATE).unwrap().revision;
    assert_eq!(
        ws.invoke_action(OWNER, OPERATE, &target("reload"), &revision),
        Err(ActionError::Disabled)
    );
    press(&mut ws, "enter");
    assert_eq!(parent(&ws).get("open"), Some(&Data::Bool(true)));
    assert!(parent(&ws).get("ran").is_none());
    filter(&mut ws, "toggle");
    assert_eq!(
        field(&ws, ViewAct::Press("enter".into())),
        Data::map([
            ("msg", "run".into()),
            ("id", "theme".into()),
            ("action", "demo.choose".into()),
            ("value", "toggle".into()),
        ])
    );
    press(&mut ws, "enter");
    assert_eq!(parent(&ws).get("ran"), Some(&Data::from("theme")));
    assert!(ws.view_actions(OWNER, OPERATE).unwrap().actions.is_empty());
}

#[test]
fn disabled_rows_keep_detail_without_a_reason() {
    let (_dir, ws) = open(
        r#"
        local palette = use "command-palette"
        return mod { view = function()
            return palette { id = "demo", open = true, commands = {
                { id = "a", label = "A", disabled = true, detail = "Absent reason" },
                { id = "b", label = "B", disabled = true, detail = "Empty reason",
                  action = "demo.choose", disabled_reason = "" },
                { id = "c", label = "C", detail = "Enabled detail", disabled_reason = "Ignore me" },
            } }
        end }
    "#,
    );
    let drawn = tree(&ws).lines();
    for expected in ["Absent reason", "Empty reason", "Enabled detail"] {
        assert!(drawn.contains(expected), "{drawn}");
    }
    assert!(!drawn.contains("Ignore me"));
    let report = ws.explain_row(OWNER, &target("b"), false).unwrap();
    assert!(
        report
            .get("declared")
            .unwrap()
            .get("reason_display")
            .is_none()
    );
}

#[test]
fn only_the_public_disabled_reason_declares_its_display_site_across_reload_and_reorder() {
    const SOURCE: &str = include_str!("../../../app/components/command-palette.luau");
    const PARENT: &str = include_str!("../../../scripts/explorer/authoring/palette/parent.luau");
    const MARKER: &str = r#"local DISABLED_REASON_PREFIX = """#;
    assert_eq!(SOURCE.matches(MARKER).count(), 1);
    let changed = SOURCE.replace(MARKER, r#"local DISABLED_REASON_PREFIX = "Unavailable: ""#);
    let (dir, mut ws) = open(PARENT);
    let file = dir.path().join("components/command-palette.luau");
    let site = SOURCE
        .lines()
        .position(|line| line.contains("detail_text = ui.text"))
        .unwrap()
        + 1;
    let check = |ws: &Workspace, expected: &str| {
        let drawn = tree(ws);
        let row = drawn
            .nodes
            .iter()
            .find(|n| n.semantic == Some(target("b")))
            .unwrap();
        assert!(row.disabled);
        assert_eq!(row.name, format!("Run B {expected}"));
        let before = ws.views_run();
        let report = ws.explain_row(OWNER, &target("b"), false).unwrap();
        assert_eq!(before, ws.views_run());
        assert_eq!(
            report.get("declared").unwrap().get("reason_display"),
            Some(&Data::map([
                ("key", "disabled_reason_prefix".into()),
                ("source_line", Data::Integer(site as i64)),
            ]))
        );
        let enabled = ws.explain_row(OWNER, &target("a"), false).unwrap();
        assert!(
            enabled
                .get("declared")
                .unwrap()
                .get("reason_display")
                .is_none()
        );
        assert!(ws.explain_row(OWNER, &target("c"), false).is_err());
        let catalog = format!("{:?}", ws.view_actions(OWNER, OPERATE).unwrap().data());
        assert!(!catalog.contains("disabled_reason_prefix"));
        let safe = format!("{report:?} {enabled:?} {catalog}");
        for value in [
            "Run B",
            "Save first",
            "Needs sync",
            "Ignore me",
            "Hors ligne",
            "Unavailable: ",
            "Local",
        ] {
            assert!(!safe.contains(value), "{safe}");
        }
    };
    for look in ["spotlight", "classic", "compact", "cards"] {
        ws.send("palette", "palette", Data::map([("look", look.into())]));
        check(&ws, "Save first");
    }
    filter(&mut ws, "run");
    fs::write(&file, changed).unwrap();
    ws.reload();
    check(&ws, "Unavailable: Save first");
    let drawn = tree(&ws).lines();
    for plain in ["Legacy", "Fallback", "Ready"] {
        assert!(drawn.contains(plain) && !drawn.contains(&format!("Unavailable: {plain}")));
    }
    assert!(!drawn.contains("Ignore me"));
    ws.send("palette", "palette", "flip".into());
    filter(&mut ws, "ru");
    check(&ws, "Unavailable: Needs sync");
    fs::write(&file, SOURCE).unwrap();
    ws.reload();
    check(&ws, "Needs sync");
    assert!(!tree(&ws).lines().contains("Unavailable: "));
}

#[test]
fn keyboard_click_and_semantic_dispatch_each_send_one_current_id() {
    let (_dir, mut ws) = open(COUNTING);
    let old = ws.view_actions(OWNER, OPERATE).unwrap().revision;
    let queued = click(&ws, "Appearance");
    press(&mut ws, "down");
    ws.send("palette", "palette", "reorder".into());
    assert!(
        ws.query_action(OWNER, OPERATE, &target("theme"))
            .unwrap()
            .item
            .selected
    );
    assert_eq!(
        ws.invoke_action(OWNER, OPERATE, &target("theme"), &old),
        Err(ActionError::Stale)
    );
    receipts(&ws, 0, None);
    press(&mut ws, "enter");
    receipts(&ws, 1, Some("theme"));
    ws.dispatch(OWNER, &queued);
    receipts(&ws, 2, Some("theme"));
    let revision = ws.view_actions(OWNER, OPERATE).unwrap().revision;
    ws.invoke_action(OWNER, OPERATE, &target("theme"), &revision)
        .unwrap();
    receipts(&ws, 3, Some("theme"));
    ws.dispatch(OWNER, &click(&ws, "Confidential"));
    receipts(&ws, 4, Some("secret"));
    filter(&mut ws, "conf");
    press(&mut ws, "enter");
    receipts(&ws, 5, Some("secret"));
    press(&mut ws, "escape");
    assert_eq!(parent(&ws).get("mode"), Some(&Data::from("closed")));
}

#[test]
fn queued_messages_cannot_bypass_a_filter_or_changed_props() {
    let (_dir, mut ws) = open(COUNTING);
    let public = click(&ws, "Appearance");
    let private = click(&ws, "Confidential");
    let submit = field(&ws, ViewAct::Press("enter".into()));
    press(&mut ws, "up");
    ws.send(OWNER, OWNER, submit.clone());
    receipts(&ws, 0, None);
    press(&mut ws, "down");
    filter(&mut ws, "appear");
    ws.dispatch(OWNER, &private);
    ws.send(OWNER, OWNER, submit);
    ws.send(OWNER, OWNER, Data::map([("pick", "theme".into())]));
    receipts(&ws, 0, None);
    let submit = field(&ws, ViewAct::Press("enter".into()));
    filter(&mut ws, "conf");
    assert!(ws.view_actions(OWNER, OPERATE).unwrap().actions.is_empty());
    ws.dispatch(OWNER, &public);
    ws.send(OWNER, OWNER, submit.clone());
    receipts(&ws, 0, None);
    filter(&mut ws, "appear");
    for mode in [
        "disabled",
        "removed",
        "rename",
        "private",
        "duplicate",
        "collision",
        "closed",
    ] {
        ws.send("palette", "palette", mode.into());
        ws.dispatch(OWNER, &public);
        ws.send(OWNER, OWNER, submit.clone());
        receipts(&ws, 0, None);
    }
}

#[test]
fn duplicate_ids_fail_closed_even_when_filter_hides_one_copy() {
    let (_dir, mut ws) = open(COUNTING);
    ws.send("palette", "palette", "duplicate".into());
    let revision = ws.view_actions(OWNER, OPERATE).unwrap().revision;
    assert_eq!(
        ws.invoke_action(OWNER, OPERATE, &target("theme"), &revision),
        Err(ActionError::Ambiguous)
    );
    press(&mut ws, "down");
    press(&mut ws, "enter");
    filter(&mut ws, "appear");
    let revision = ws.view_actions(OWNER, OPERATE).unwrap().revision;
    assert_eq!(
        ws.invoke_action(OWNER, OPERATE, &target("theme"), &revision),
        Err(ActionError::Disabled)
    );
    press(&mut ws, "enter");
    receipts(&ws, 0, None);
}

#[test]
#[ignore = "set PALETTE_BASE to the original component and run with --ignored --nocapture"]
fn filter_cost() {
    use std::time::Instant;

    let base = fs::read_to_string(std::env::var("PALETTE_BASE").unwrap()).unwrap();
    let (_base_dir, mut before) = open_component(DEMO, &base);
    let (_current_dir, mut after) = open(DEMO);
    let mut samples = Vec::new();
    for cycle in 0..220 {
        for query in ["toggle", ""] {
            let mut pair = [("before", &mut before), ("after", &mut after)];
            if cycle % 2 != 0 {
                pair.reverse();
            }
            for (version, ws) in pair {
                let msg = field(ws, ViewAct::Fill(query.into()));
                let start = Instant::now();
                ws.send(OWNER, OWNER, msg);
                let ns = start.elapsed().as_nanos();
                let drawn = tree(ws).lines();
                assert!(drawn.contains("Toggle light and dark"));
                assert_eq!(drawn.contains("New terminal tab"), query.is_empty());
                if cycle >= 20 {
                    samples.push((cycle - 20, query, version, ns));
                }
            }
        }
    }
    println!("cycle,query,version,ns");
    for (cycle, query, version, ns) in samples {
        println!("{cycle},{query},{version},{ns}");
    }
}
