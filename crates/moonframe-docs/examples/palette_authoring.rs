//! Headless behavioral checker. Run through scripts/explorer/authoring/palette/trial.py.
use {
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, Data, Input, Node, SemanticAction, Workspace,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{env, fs, path::Path, time::Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OWNER: &str = "palette/command-palette#demo";
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};
const PARENT: &str = include_str!("../../../scripts/explorer/authoring/palette/parent.luau");
const LOOKS: &[&str] = &["spotlight", "classic", "compact", "cards"];

fn target(id: &str) -> SemanticAction {
    SemanticAction {
        action: "demo.choose".into(),
        id: id.into(),
    }
}

fn clean(ws: &Workspace) -> Result<()> {
    if !ws.problems().is_empty() {
        return Err(format!("load or draw failed: {:?}", ws.problems()).into());
    }
    Ok(())
}

fn state(ws: &Workspace, owner: &str) -> Result<Value> {
    Ok(to_json(
        &ws.slot(owner)
            .and_then(|s| s.state())
            .ok_or("missing state")??,
    ))
}

fn receipts(ws: &mut Workspace, count: u64, last: &str) -> Result<()> {
    clean(ws)?;
    let parent = state(ws, "palette")?;
    if parent["count"] != count || parent["last"] != last {
        return Err(
            format!("expected {count} parent messages ending in {last:?}, got {parent}").into(),
        );
    }
    if !ws.take_outbox().is_empty() || !ws.take_requests().is_empty() {
        return Err("unexpected provider or host effects".into());
    }
    Ok(())
}

fn visit<'a>(node: &'a Node, nodes: &mut Vec<&'a Node>) {
    nodes.push(node);
    match node {
        Node::Stack(stack) => {
            for child in &stack.children {
                visit(child, nodes);
            }
        },
        Node::Overlay(overlay) if overlay.open => visit(&overlay.content, nodes),
        _ => {},
    }
}

fn nodes(ws: &Workspace) -> Result<Vec<&Node>> {
    clean(ws)?;
    let root = ws
        .slot(OWNER)
        .and_then(|s| s.view())
        .ok_or("missing palette")?;
    let mut result = Vec::new();
    visit(root, &mut result);
    Ok(result)
}

fn field(ws: &Workspace) -> Result<&Input> {
    nodes(ws)?
        .into_iter()
        .find_map(|n| match n {
            Node::Input(input)
                if input.id.as_deref() == Some("query")
                    && !input.disabled
                    && input.focus
                    && input.to.is_none() =>
            {
                Some(input)
            },
            _ => None,
        })
        .ok_or_else(|| "missing enabled query or focus request".into())
}

fn query(ws: &mut Workspace, text: &str) -> Result<()> {
    let change = field(ws)?.change.as_ref().ok_or("missing query binding")?;
    ws.send(OWNER, OWNER, Input::message(change, text));
    Ok(())
}

fn press(ws: &mut Workspace, key: &str) -> Result<()> {
    let input = field(ws)?;
    let msg = if key == "enter" {
        input.submit.as_ref().ok_or("missing submit")?
    } else {
        &input
            .keys
            .iter()
            .find(|(k, _)| k.key == key)
            .ok_or_else(|| format!("missing {key}"))?
            .1
    };
    ws.send(
        OWNER,
        OWNER,
        Input::message(msg, input.value.as_deref().unwrap_or_default()),
    );
    Ok(())
}

fn rows(ws: &Workspace) -> Result<Vec<&Node>> {
    Ok(nodes(ws)?.into_iter().filter(|n| {
        matches!(n, Node::Stack(s) if s.look.class.iter().any(|c| c == "command-palette-row"))
    }).collect())
}

fn texts(node: &Node) -> Vec<&str> {
    let mut all = Vec::new();
    visit(node, &mut all);
    all.into_iter()
        .filter_map(|n| match n {
            Node::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect()
}

// Compare actual row subtrees, including private rows, separately from the public catalog.
fn check_draw(
    ws: &Workspace,
    edited: bool,
    flipped: bool,
    filter: &str,
    index: usize,
) -> Result<()> {
    let child = state(ws, OWNER)?;
    if child["query"] != filter
        || child["highlighted"] != index
        || field(ws)?.value.as_deref().unwrap_or_default() != filter
    {
        return Err(format!("expected {filter:?} at {index}, got {child}").into());
    }
    let reason = if flipped {
        "Needs sync"
    } else {
        "Save first"
    };
    let detail = if edited {
        format!("Local · Unavailable: {reason}")
    } else {
        reason.to_owned()
    };
    let private = if edited {
        "Unavailable: Hors ligne"
    } else {
        "Hors ligne"
    };
    let mut expected = vec![
        vec!["Run A", "Ready"],
        vec!["Run B", &detail],
        vec!["Run C", private],
        vec!["Run D", "Legacy"],
        vec!["Run F", "Fallback"],
    ];
    if flipped {
        expected.swap(0, 1);
    }
    if filter.is_empty() {
        expected.push(vec!["Open file"]);
    }
    let parent = state(ws, "palette")?;
    let look = parent["look"].as_str().ok_or("missing look")?;
    let class = format!("command-palette-{look}-row");
    let built = rows(ws)?;
    let actual: Vec<_> = built.iter().map(|n| texts(n)).collect();
    if actual != expected {
        return Err(format!("expected rows {expected:?}, got {actual:?}").into());
    }
    for (position, (node, labels)) in built.iter().zip(expected).enumerate() {
        let Node::Stack(row) = node else {
            return Err("expected stack".into());
        };
        let (public, enabled) = match labels.first().copied() {
            Some("Run A") => (Some(target("a")), true),
            Some("Run B") => (Some(target("b")), false),
            Some("Open file") => (None, true),
            _ => (None, false),
        };
        if !row.look.class.contains(&class)
            || node.semantic_action() != public.as_ref()
            || row.action.is_some() != enabled
            || row.selected != (enabled && position + 1 == index)
        {
            return Err(format!("wrong public target, click or selection on {labels:?}").into());
        }
    }
    let catalog = ws.view_actions(OWNER, SCOPE)?;
    if catalog.actions.len() != 2 || !ws.view_actions("palette", SCOPE)?.actions.is_empty() {
        return Err("wrong public surface".into());
    }
    for (id, disabled) in [("a", false), ("b", true)] {
        if !catalog
            .actions
            .iter()
            .any(|a| a.target == target(id) && a.disabled == disabled && !a.ambiguous)
        {
            return Err(format!("wrong availability for {id}").into());
        }
    }
    Ok(())
}

fn reload(ws: &mut Workspace, file: &Path, source: &str) -> Result<u128> {
    fs::write(file, source)?;
    let start = Instant::now();
    ws.reload();
    let ns = start.elapsed().as_nanos();
    clean(ws)?;
    Ok(ns)
}

fn run(before: &str, after: &str, look: &str) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("mods/palette"))?;
    fs::create_dir(root.join("components"))?;
    fs::write(
        root.join("main.luau"),
        "return mod { view = function() return ui.mount 'palette' end }",
    )?;
    fs::write(root.join("mods/palette/main.luau"), PARENT)?;
    fs::write(
        root.join("components/kbd.luau"),
        include_str!("../../../app/components/kbd.luau"),
    )?;
    fs::write(
        root.join("components/key-hints.luau"),
        include_str!("../../../app/components/key-hints.luau"),
    )?;
    let file = root.join("components/command-palette.luau");
    fs::write(&file, before)?;
    let mut ws = Workspace::open(root, false);
    clean(&ws)?;
    ws.send(
        "palette",
        "palette",
        Data::map([("look", Data::from(look))]),
    );
    check_draw(&ws, false, false, "", 1)?;
    query(&mut ws, "run")?;
    press(&mut ws, "down")?;
    check_draw(&ws, false, false, "run", 2)?;
    let old = ws.view_actions(OWNER, SCOPE)?.revision;
    let apply_ns = reload(&mut ws, &file, after)?;
    check_draw(&ws, true, false, "run", 2)?;
    let current = ws.view_actions(OWNER, SCOPE)?.revision;
    if ws.invoke_action(OWNER, SCOPE, &target("a"), &old) != Err(ActionError::Stale)
        || ws.invoke_action(OWNER, SCOPE, &target("b"), &current) != Err(ActionError::Disabled)
    {
        return Err("expected stale A and disabled B".into());
    }
    let explanation = to_json(&ws.explain_row(OWNER, &target("b"), false)?);
    let action = &explanation["declared"]["action"];
    if explanation["observed"]["disabled"] != true
        || action["enabled"] != false
        || action["reason"] != "unavailable"
        || action["effects"] != json!(["send"])
        || explanation.to_string().contains("Save first")
    {
        return Err(format!("expected redacted disabled send, got {explanation}").into());
    }
    press(&mut ws, "enter")?;
    check_draw(&ws, true, false, "run", 2)?;
    receipts(&mut ws, 0, "")?;
    press(&mut ws, "up")?;
    press(&mut ws, "enter")?;
    receipts(&mut ws, 1, "a")?;
    check_draw(&ws, true, false, "", 1)?;
    let revision = ws.view_actions(OWNER, SCOPE)?.revision;
    ws.invoke_action(OWNER, SCOPE, &target("a"), &revision)?;
    receipts(&mut ws, 2, "a")?;
    let click = rows(&ws)?
        .into_iter()
        .find(|n| texts(n) == ["Open file"])
        .and_then(|n| match n {
            Node::Stack(s) => s.action.clone(),
            _ => None,
        })
        .ok_or("missing private click")?;
    ws.dispatch(OWNER, &click);
    receipts(&mut ws, 3, "e")?;
    query(&mut ws, "Hors")?;
    if !rows(&ws)?.is_empty() || !ws.view_actions(OWNER, SCOPE)?.actions.is_empty() {
        return Err("reason became searchable or filtered action remained".into());
    }
    ws.send("palette", "palette", Data::from("flip"));
    query(&mut ws, "ru")?;
    press(&mut ws, "down")?;
    check_draw(&ws, true, true, "ru", 2)?;
    let undo_ns = reload(&mut ws, &file, before)?;
    check_draw(&ws, false, true, "ru", 2)?;
    receipts(&mut ws, 3, "e")?;
    Ok(json!({"look":look, "apply_ns":apply_ns, "undo_ns":undo_ns,
        "disabled_explanation":explanation, "parent":state(&ws, "palette")?}))
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [starter, candidate] = args.as_slice() else {
        return Err("usage: palette_authoring STARTER CANDIDATE".into());
    };
    let before = fs::read_to_string(starter)?;
    let after = fs::read_to_string(candidate)?;
    let mut results = Vec::new();
    for look in LOOKS {
        results.push(run(&before, &after, look).map_err(|err| format!("{look}: {err}"))?);
    }
    println!("{}", serde_json::to_string(&results)?);
    Ok(())
}
