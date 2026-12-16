//! Run the shipped tabs demo or a submitted main.luau against the same workspace checks.
use {
    moonframe_core::{
        Action, ActionError, ActionPermission, ActionScope, Data, KeyAnswer, Node, Pressed,
        SemanticAction, Stack, ViewWork, Workspace,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{env, fs, time::Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DEMO: &str = include_str!("../../../app/components/demos/tabs.luau");
const TABS: &str = include_str!("../../../app/components/tabs.luau");
const OWNER: &str = "shell";
const OPERATE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn close(id: &str) -> SemanticAction {
    SemanticAction {
        action: "demo.close".into(),
        id: id.into(),
    }
}

fn workspace(source: &str, component: &str) -> Result<(tempfile::TempDir, Workspace)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("components"))?;
    fs::write(root.join("components/tabs.luau"), component)?;
    fs::write(
        root.join("components/segmented.luau"),
        include_str!("../../../app/components/segmented.luau"),
    )?;
    fs::write(root.join("main.luau"), source)?;
    let ws = Workspace::open(root, false);
    root_stack(&ws)?;
    Ok((dir, ws))
}

fn root_stack(ws: &Workspace) -> Result<&Stack> {
    if !ws.problems().is_empty() {
        return Err(format!("workspace problems: {:?}", ws.problems()).into());
    }
    match ws.slot(OWNER).and_then(|s| s.view()) {
        Some(Node::Stack(s)) => Ok(s),
        _ => Err("missing root stack".into()),
    }
}

fn children(stack: &Stack) -> impl Iterator<Item = &Stack> {
    stack.children.iter().filter_map(|n| match n {
        Node::Stack(child) => Some(child),
        _ => None,
    })
}

fn cells(ws: &Workspace) -> Result<Vec<&Stack>> {
    let strip = children(root_stack(ws)?)
        .find(|s| s.look.class.iter().any(|c| c == "tabs"))
        .ok_or("missing tab strip")?;
    Ok(children(strip)
        .filter(|s| s.look.class.iter().any(|c| c == "tabs-tab"))
        .collect())
}

fn cell<'a>(ws: &'a Workspace, id: &str) -> Result<&'a Stack> {
    cells(ws)?
        .into_iter()
        .find(|s| s.key.as_deref() == Some(id))
        .ok_or_else(|| format!("missing tab {id}").into())
}

fn control<'a>(ws: &'a Workspace, id: &str) -> Result<&'a Stack> {
    cell(ws, id)?
        .children
        .iter()
        .find_map(|n| match n {
            Node::Stack(row) if n.semantic_action() == Some(&close(id)) => Some(row),
            _ => None,
        })
        .ok_or_else(|| format!("missing close on {id}").into())
}

fn state(ws: &Workspace) -> Result<Value> {
    Ok(to_json(
        &ws.slot(OWNER)
            .and_then(|s| s.state())
            .ok_or("missing state")??,
    ))
}

fn check(ws: &mut Workspace, order: &[&str], selected: &str, pinned: &[&str]) -> Result<()> {
    let s = state(ws)?;
    let rows = cells(ws)?;
    let tabs = s["tabs"].as_array().ok_or("missing tabs")?;
    let catalog = ws.view_actions(OWNER, OPERATE)?;
    if rows.len() != order.len()
        || tabs.len() != order.len()
        || s["selected"] != selected
        || catalog.actions.len() != order.len()
    {
        return Err(format!("wrong selection, count or catalog for {order:?}").into());
    }
    for ((row, tab), id) in rows.iter().zip(tabs).zip(order.iter().copied()) {
        let disabled = pinned.contains(&id);
        let item = ws.query_action(OWNER, OPERATE, &close(id))?.item;
        if row.key.as_deref() != Some(id)
            || tab["id"] != id
            || row.selected != (selected == id)
            || (tab["pinned"] == true) != disabled
            || item.disabled != disabled
            || item.supported == disabled
            || control(ws, id)?.action.is_some() == disabled
        {
            return Err(format!("wrong identity, selection or availability on {id}").into());
        }
    }
    if !ws.take_outbox().is_empty() || !ws.take_requests().is_empty() {
        return Err("unexpected external effect".into());
    }
    Ok(())
}

fn key(ws: &Workspace) -> Result<Data> {
    let keys = &root_stack(ws)?.keys;
    let pressed = Pressed {
        key: "backspace",
        text: None,
        cmd: true,
        ctrl: false,
        alt: false,
        shift: false,
    };
    let KeyAnswer::SendOnce(msg) = keys.answer(None, &pressed, true, false, false) else {
        return Err("missing single-press close shortcut".into());
    };
    let other = Pressed {
        cmd: false,
        ctrl: true,
        ..pressed
    };
    if keys.answer(None, &pressed, true, false, true) != KeyAnswer::Held
        || keys.answer(None, &other, false, false, false) != KeyAnswer::SendOnce(msg)
    {
        return Err("inconsistent held or non-Mac shortcut".into());
    }
    Ok(msg.clone())
}

fn updates(ws: &Workspace, expected: usize) -> Result<()> {
    let n = ws
        .slot(OWNER)
        .ok_or("missing owner")?
        .view_history()
        .filter(|s| s.succeeded && s.work == ViewWork::Update)
        .count();
    if n != expected {
        return Err(format!("expected {expected} successful updates, got {n}").into());
    }
    Ok(())
}

fn select(ws: &mut Workspace, id: &str) -> Result<()> {
    let click = cell(ws, id)?.action.clone().ok_or("missing select")?;
    ws.dispatch(OWNER, &click);
    Ok(())
}

// Host-side observation on synthetic inputs only. Public explanation never gets state.
fn explain(ws: &Workspace, id: &str, revision: &str, allow_pin: bool) -> Result<Value> {
    let target = close(id);
    let snapshot = ws.query_action(OWNER, OPERATE, &target)?;
    if snapshot.revision != revision {
        return Err(ActionError::Stale.into());
    }
    let report = to_json(&ws.explain_row(OWNER, &target, false)?);
    let action = &report["declared"]["action"];
    let disabled = snapshot.item.disabled;
    let reason = if disabled {
        "unavailable"
    } else {
        "available"
    };
    if report["observed"]["disabled"] != disabled
        || action["enabled"] != !disabled
        || action["reason"] != reason
        || !action["source_line"].is_number()
        || (disabled && !action["availability_line"].is_number())
        || ["ledger-api", "harbor-docs", "pinned", "square-terminal"]
            .iter()
            .any(|s| report.to_string().contains(s))
    {
        return Err(format!("unexpected explanation: {report}").into());
    }
    if !allow_pin {
        return Ok(report);
    }
    let s = state(ws)?;
    let tab = s["tabs"]
        .as_array()
        .and_then(|tabs| tabs.iter().find(|t| t["id"] == id))
        .ok_or("missing guard input")?;
    let pinned = tab["pinned"] == true;
    if pinned != disabled {
        return Err("availability disagrees with authorized input".into());
    }
    Ok(json!({"observed_pinned":pinned,"public":report}))
}

fn run(source: &str) -> Result<Value> {
    let (_dir, mut ws) = workspace(source, TABS)?;
    let initial = ["api", "docs", "forge", "notes"];
    check(&mut ws, &initial, "api", &["api"])?;
    let before = ws.view_actions(OWNER, OPERATE)?.revision;
    let pinned = explain(&ws, "api", &before, true)?;
    if explain(&ws, "api", &before, false)? != pinned["public"] {
        return Err("unexpected public input".into());
    }
    let read = ActionScope {
        permission: ActionPermission::Read,
        ..OPERATE
    };
    let foreign = ActionScope {
        namespace: Some("other"),
        ..OPERATE
    };
    ws.trace_view(OWNER, true);
    if ws.query_action(OWNER, foreign, &close("docs")) != Err(ActionError::Unauthorized)
        || ws.invoke_action(OWNER, read, &close("docs"), &before) != Err(ActionError::Unauthorized)
        || ws.invoke_action(OWNER, OPERATE, &close("api"), &before) != Err(ActionError::Disabled)
    {
        return Err("expected denied scope and disabled close".into());
    }
    updates(&ws, 0)?;
    ws.send(OWNER, OWNER, key(&ws)?);
    updates(&ws, 1)?;
    check(&mut ws, &initial, "api", &["api"])?;

    // Change just the pin, leaving the tab selected, to compare the two draws.
    ws.send(OWNER, OWNER, Data::from("toggle-pin"));
    check(&mut ws, &initial, "api", &[])?;
    let unpinned = explain(&ws, "api", &ws.view_actions(OWNER, OPERATE)?.revision, true)?;
    let queued_click = control(&ws, "api")?
        .action
        .clone()
        .ok_or("missing unpinned click")?;
    let queued_key = key(&ws)?;
    ws.send(OWNER, OWNER, Data::from("toggle-pin"));
    let queued = ws.query_action(OWNER, OPERATE, &close("docs"))?;
    ws.send(OWNER, OWNER, Data::from("rotate"));
    let order = ["docs", "forge", "notes", "api"];
    check(&mut ws, &order, "api", &["api"])?;
    ws.trace_view(OWNER, true);
    if ws.invoke_action(OWNER, OPERATE, &queued.item.target, &queued.revision)
        != Err(ActionError::Stale)
        || explain(&ws, "docs", &queued.revision, true).is_ok()
    {
        return Err("accepted stale request after reorder".into());
    }
    updates(&ws, 0)?;
    ws.dispatch(OWNER, &queued_click);
    ws.send(OWNER, OWNER, queued_key);
    updates(&ws, 2)?;
    check(&mut ws, &order, "api", &["api"])?;

    let fresh = ws.query_action(OWNER, OPERATE, &queued.item.target)?;
    ws.trace_view(OWNER, true);
    ws.invoke_action(OWNER, OPERATE, &fresh.item.target, &fresh.revision)?;
    if ws.invoke_action(OWNER, OPERATE, &fresh.item.target, &fresh.revision)
        != Err(ActionError::Stale)
    {
        return Err("accepted duplicate close".into());
    }
    updates(&ws, 1)?;
    check(&mut ws, &["forge", "notes", "api"], "api", &["api"])?;
    let click = control(&ws, "notes")?
        .action
        .clone()
        .ok_or("missing pointer close")?;
    ws.trace_view(OWNER, true);
    ws.dispatch(OWNER, &click);
    updates(&ws, 1)?;
    check(&mut ws, &["forge", "api"], "api", &["api"])?;
    select(&mut ws, "forge")?;
    check(&mut ws, &["forge", "api"], "forge", &["api"])?;
    ws.send(OWNER, OWNER, Data::from("toggle-pin"));
    check(&mut ws, &["forge", "api"], "forge", &["api", "forge"])?;
    ws.send(OWNER, OWNER, key(&ws)?);
    check(&mut ws, &["forge", "api"], "forge", &["api", "forge"])?;
    ws.send(OWNER, OWNER, Data::from("toggle-pin"));
    ws.trace_view(OWNER, true);
    ws.send(OWNER, OWNER, key(&ws)?);
    updates(&ws, 1)?;
    check(&mut ws, &["api"], "api", &["api"])?;
    Ok(
        json!({"pinned":pinned,"unpinned":unpinned,"order_after_rotate":order,
        "stale_invoke":"stale","repinned_local_requests":2,
        "accepted_once":{"semantic":"docs","pointer":"notes","keyboard":"forge"},
        "remaining_selected":state(&ws)?["selected"]}),
    )
}

const PRIVATE: &str = r#"
local tabs = use "tabs"
return mod {
    init = function() return { current = "one" } end,
    update = function(state, msg) state.current = msg end,
    view = function(state)
        return ui.column {
            tabs {
                selected = state.current, close = "remove", to = "other",
                tabs = {
                    { id = "one", label = "Same" },
                    { id = "two", label = "Same", closable = false },
                    { label = "Secret", closable = true },
                    { id = "four", label = "Fourth" },
                },
            },
        }
    end,
}
"#;

fn private(ws: &Workspace) -> Result<()> {
    if !ws.view_actions(OWNER, OPERATE)?.actions.is_empty() {
        return Err("ordinary caller exposed actions".into());
    }
    let expected = [Some("one"), None, Some("Secret"), None];
    let rows = cells(ws)?;
    if rows.len() != expected.len() {
        return Err("missing private row".into());
    }
    for (row, expected) in rows.iter().zip(expected) {
        let click = children(row).find_map(|s| s.action.clone());
        if click
            != expected.map(|id| Action::Send {
                to: Some("other".into()),
                msg: Data::map([("remove", Data::from(id))]),
            })
        {
            return Err("changed private close".into());
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let source = args.next().map(fs::read_to_string).transpose()?;
    let mut result = run(source.as_deref().unwrap_or(DEMO))?;
    let (_dir, ws) = workspace(PRIVATE, TABS)?;
    private(&ws)?;
    if let Some(path) = args.next() {
        let old = fs::read_to_string(path)?;
        let (_old_dir, mut baseline) = workspace(PRIVATE, &old)?;
        let mut current = ws;
        private(&baseline)?;
        let mut samples = Vec::new();
        for i in 0..36 {
            let mut pair = [0_u128; 2];
            let mut arms = [(0, &mut baseline), (1, &mut current)];
            if i % 2 == 1 {
                arms.reverse();
            }
            for (index, ws) in arms {
                let views = ws.views_run();
                let start = Instant::now();
                ws.send(OWNER, OWNER, Data::from("one"));
                pair[index] = start.elapsed().as_nanos();
                if ws.views_run() == views {
                    return Err("no redraw".into());
                }
                private(ws)?;
            }
            if i >= 4 {
                samples.push(pair);
            }
        }
        result["private_send_ns_before_after"] = json!(samples);
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        Action, DEMO, Data, OPERATE, OWNER, PRIVATE, Result, TABS, cells, children, close, key,
        private, root_stack, run, state, workspace,
    };

    #[test]
    fn mixed_strip_never_publishes_a_label_or_hidden_close() -> Result<()> {
        let source = r#"
local tabs = use "tabs"
local function action(id)
    return ui.declare_action {
        action = "demo.close", id = id, effects = {},
        available = function() return true, "available" end,
    }
end
return mod {
    view = function()
        return ui.column {
            tabs {
                closable = true,
                close_actions = { one = action("one"), Secret = action("Secret"), hidden = action("hidden") },
                tabs = {
                    { id = "one", label = "Same" },
                    { id = "two", label = "Same" },
                    { label = "Secret" },
                    { id = "hidden", label = "Hidden", closable = false },
                    { id = "pinned", label = "Private", pinned = true },
                },
            },
        }
    end,
}
"#;
        let (_dir, ws) = workspace(source, TABS)?;
        let catalog = ws.view_actions(OWNER, OPERATE)?;
        let targets: Vec<_> = catalog.actions.iter().map(|a| a.target.clone()).collect();
        assert_eq!(targets, [close("one")]);
        let rows = cells(&ws)?;
        for (row, id) in rows[1..]
            .iter()
            .zip([Some("two"), Some("Secret"), None, None])
        {
            let click = children(row).find_map(|s| s.action.clone());
            assert_eq!(
                click,
                id.map(|id| Action::Send {
                    to: None,
                    msg: Data::map([("close", Data::from(id))])
                })
            );
        }
        Ok(())
    }

    #[test]
    fn close_after_reorder() -> Result<()> {
        run(DEMO)?;
        Ok(())
    }

    #[test]
    fn closing_the_last_tab_clears_the_binding_and_never_reuses_an_id() -> Result<()> {
        let (_dir, mut ws) = workspace(DEMO, TABS)?;
        ws.send(OWNER, OWNER, Data::from("toggle-pin"));
        for selected in ["api", "docs", "forge", "notes"] {
            assert_eq!(state(&ws)?["selected"], selected);
            ws.send(OWNER, OWNER, key(&ws)?);
        }
        assert!(cells(&ws)?.is_empty());
        assert!(state(&ws)?["selected"].is_null());
        assert!(root_stack(&ws)?.keys.is_empty());
        assert!(ws.view_actions(OWNER, OPERATE)?.actions.is_empty());
        for expected in ["new-1", "new-2"] {
            ws.send(OWNER, OWNER, Data::from("new-tab"));
            assert_eq!(state(&ws)?["selected"], expected);
            let action = ws.query_action(OWNER, OPERATE, &close(expected))?;
            ws.invoke_action(OWNER, OPERATE, &action.item.target, &action.revision)?;
            assert!(cells(&ws)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn ordinary_caller() -> Result<()> {
        let (_dir, ws) = workspace(PRIVATE, TABS)?;
        private(&ws)
    }
}
