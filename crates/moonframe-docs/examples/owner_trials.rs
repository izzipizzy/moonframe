//! Run a submitted Luau owner against actual components and record each draw.
//! The input and observations are private to the synthetic authoring study.
use {
    moonframe_core::{
        Action, ActionError, ActionPermission, ActionScope, Data, KeyAnswer, Keys, Node, Pressed,
        SHELL, SemanticAction, Workspace,
    },
    moonframe_providers::{from_json, to_json},
    serde_json::{Value, json},
    std::{env, fs, io, path::Path, time::Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

fn key(keys: &Keys, key: &str) -> Option<Value> {
    let press = Pressed {
        key,
        text: None,
        cmd: key != "escape",
        alt: false,
        shift: false,
        ctrl: false,
    };
    match keys.answer(None, &press, true, false, false) {
        KeyAnswer::Send(data) | KeyAnswer::SendOnce(data) => Some(to_json(data)),
        _ => None,
    }
}

fn observe(node: &Node, draw: &mut Vec<Value>) -> Result<()> {
    match node {
        Node::Stack(stack) => {
            if let Some(Action::Send { to: None, msg }) = &stack.action {
                draw.push(json!({"click":to_json(msg)}));
            }
            for name in ["enter", "s"] {
                if let Some(msg) = key(&stack.keys, name) {
                    draw.push(json!({"key":name, "msg":msg}));
                }
            }
            for child in &stack.children {
                observe(child, draw)?;
            }
        },
        Node::Overlay(layer) if layer.open => {
            draw.push(json!({"backdrop":layer.dismiss.as_ref().map(to_json),
                "escape":key(&layer.keys, "escape")}));
            observe(&layer.content, draw)?;
        },
        Node::Input(input) => {
            let esc = input
                .keys
                .iter()
                .find(|(k, _)| k.key == "escape")
                .map(|(_, m)| to_json(m));
            draw.push(
                json!({"field":input.id,"focus":input.focus,"escape":esc,"value":input.value}),
            );
        },
        Node::Button(b) if node.semantic_action().is_some() => {
            let reason = b.declaration.as_ref().map(|d| d.reason.name());
            draw.push(json!({"button":b.label,"disabled":b.disabled,"reason":reason}));
        },
        Node::Text(t) => draw.push(json!({"text":t.text})),
        Node::Problem(detail) => return Err(detail.clone().into()),
        _ => {},
    }
    Ok(())
}

fn snapshot(ws: &mut Workspace) -> Result<Value> {
    if !ws.problems().is_empty() || !ws.take_requests().is_empty() || !ws.take_outbox().is_empty() {
        return Err(format!(
            "workspace error or unexpected external effect: {:?}",
            ws.problems()
        )
        .into());
    }
    let slot = ws.slot(SHELL).ok_or("missing owner")?;
    let state = slot.state().ok_or("missing state")??;
    let mut draw = Vec::new();
    observe(slot.view().ok_or("missing view")?, &mut draw)?;
    Ok(json!({"state":to_json(&state),"draw":draw}))
}

fn run(source: &Path, request: &Value) -> Result<Value> {
    let folder = tempfile::tempdir()?;
    let components = folder.path().join("components");
    fs::create_dir(&components)?;
    for name in [
        "avatar",
        "dialog",
        "dropdown",
        "kbd",
        "menu",
        "search-field",
        "settings-row",
        "table",
        "tree",
    ] {
        let file = format!("{name}.luau");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../app/components")
                .join(&file),
            components.join(file),
        )?;
    }
    fs::copy(source, folder.path().join("main.luau"))?;
    let mut ws = Workspace::open(folder.path(), false);
    let mut draws = vec![snapshot(&mut ws)?];
    let target = SemanticAction {
        action: request["action"]
            .as_str()
            .ok_or("missing action")?
            .to_owned(),
        id: request["id"].as_str().ok_or("missing id")?.to_owned(),
    };
    let original = ws.query_action(SHELL, SCOPE, &target)?;
    for step in request["steps"].as_array().ok_or("missing steps")? {
        if let Some(command) = step.as_str() {
            match command {
                "stale" => {
                    if ws.invoke_action(SHELL, SCOPE, &target, &original.revision)
                        != Err(ActionError::Stale)
                    {
                        return Err("stale invocation did not fail closed".into());
                    }
                },
                "invoke" | "disabled" => {
                    let now = ws.query_action(SHELL, SCOPE, &target)?;
                    let result = ws.invoke_action(SHELL, SCOPE, &target, &now.revision);
                    if command == "invoke" {
                        result?;
                    } else if !now.item.disabled || result != Err(ActionError::Disabled) {
                        return Err("public target still enabled".into());
                    }
                },
                _ => return Err("unexpected step".into()),
            }
        } else {
            let message: Data = from_json(step)?;
            ws.send(SHELL, SHELL, message);
        }
        draws.push(snapshot(&mut ws)?);
    }
    let mut reload_ns = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        ws.reload();
        reload_ns.push(start.elapsed().as_nanos());
        if Some(&snapshot(&mut ws)?) != draws.last() {
            return Err("reload changed final state or controls".into());
        }
    }
    Ok(json!({"draws":draws,"reload_ns":reload_ns}))
}

fn main() -> Result<()> {
    let path = env::args_os()
        .nth(1)
        .ok_or("usage: owner_trials main.luau < steps.json")?;
    let request = serde_json::from_reader(io::stdin().lock())?;
    println!("{}", run(Path::new(&path), &request)?);
    Ok(())
}
