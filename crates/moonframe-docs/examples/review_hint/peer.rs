//! The peer only speaks the public JSON Lines protocol. Its task is to
//! emphasize guidance for one disabled control that writes and reloads.
use {
    serde_json::{Value, json},
    std::io::{self, Write},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn ask(request: Value) -> Result<Value> {
    println!("{request}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let reply: Value = serde_json::from_str(&line)?;
    if let Some(problem) = reply.get("error") {
        return Err(format!("request failed ({problem})").into());
    }
    Ok(reply)
}

pub(crate) fn run() -> Result<()> {
    let description = ask(json!({"method":"describe"}))?;
    let methods = description["requests"].as_array().ok_or("no methods")?;
    if !methods.contains(&json!({"method":"actions"}))
        || !methods.iter().any(|item| item["method"] == "propose")
    {
        return Err("discovery and proposal access required".into());
    }
    let catalog = ask(json!({"method":"actions"}))?;
    let mut candidates = Vec::new();
    for item in catalog["actions"].as_array().ok_or("no catalog")? {
        if item["supported"] != true || item["disabled"] != true || item["ambiguous"] != false {
            continue;
        }
        let mut request = json!({
            "method":"explain", "owner":catalog["owner"], "revision":catalog["revision"],
            "action":item["action"], "id":item["id"]
        });
        let report = ask(request.clone())?;
        let declaration = &report["declared"]["action"];
        let Some(effects) = declaration["effects"].as_array() else {
            continue;
        };
        if declaration["enabled"] != false
            || !declaration["reason"].is_string()
            || !effects.contains(&json!("write"))
            || !effects.contains(&json!("reload"))
        {
            continue;
        }
        let Some(changes) = report["proposal"]["changes"].as_array() else {
            continue;
        };
        // Prefer the lighter of the available emphasis options.
        if let Some(change) = ["hint_semibold", "hint_bold"]
            .into_iter()
            .find(|v| changes.contains(&json!(v)))
        {
            request["method"] = json!("propose");
            request["change"] = json!(change);
            candidates.push(request);
        }
    }
    let [request] = candidates.as_slice() else {
        return Err("need exactly one eligible control".into());
    };
    let result = ask(request.clone())?;
    if result != json!({"proposed":true,"changed_styles":1}) {
        return Err("unexpected preview".into());
    }
    // End with a separate turn so the host can review while the connection
    // is still live. The host keeps its decision and the patch private.
    if ask(json!({"method":"status"}))?["current"] != true {
        return Err("the picked draw changed during review".into());
    }
    Ok(())
}
