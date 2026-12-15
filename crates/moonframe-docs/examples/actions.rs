//! One local workspace per process. One JSON object per line on stdin/stdout.
//! No provider processes, editor windows or network services.
use {
    moonframe_core::{ActionPermission, ActionScope, AppLayer, Roots, SemanticAction, Workspace},
    moonframe_providers::{from_json, to_json},
    serde_json::{Value, json},
    std::{
        env, fs,
        io::{self, BufRead, IsTerminal, Write},
        path::Path,
    },
};

const OWNERS: &[&str] = &["explorer", "looks"];

fn workspace() -> Result<(tempfile::TempDir, Workspace), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("main.luau"),
        r#"
        return mod { view = function()
            return ui.column { ui.mount "explorer", ui.mount "looks" }
        end }
    "#,
    )?;
    let roots = Roots::hosted(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        AppLayer {
            path: dir.path().to_owned(),
            keep: vec!["explorer".into(), "editor".into(), "looks".into()],
        },
        vec![],
        None,
    );
    let mut ws = Workspace::open(roots, false);
    ws.set_host(
        "files",
        from_json(&json!({
            "root": "sample", "path": "/sample", "available": true,
            "dirs": {
                "": [{"name":"src","dir":true},{"name":"readme.md","dir":false}],
                "src": [{"name":"main.rs","dir":false}]
            }
        }))?,
    );
    Ok((dir, ws))
}

fn describe(permission: ActionPermission) -> Value {
    json!({
        "version": 1,
        "owners": OWNERS,
        "permission": if permission == ActionPermission::Read { "read" } else { "operate" },
        "usage": "Start with --operate to invoke. Send one object per line. Rediscover after a draw.",
        "requests": [
            {"method":"describe"},
            {"method":"actions","owner":"string"},
            {"method":"invoke","owner":"string","action":"string","id":"string","revision":"string"}
        ],
        "example": {"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"copy from actions"},
        "invoke": {"requires":"operate","effect":"dispatch a local click, external effects stay offline"},
        "error": {"code":"string"}
    })
}

fn failure(code: &str) -> Value {
    json!({"error":{"code":code}})
}

fn request(ws: &mut Workspace, permission: ActionPermission, input: &Value) -> Value {
    let invalid = || failure("invalid_request");
    let Some(fields) = input.as_object() else {
        return invalid();
    };
    let string = |key: &str| fields.get(key).and_then(Value::as_str);
    let method = string("method");
    if method == Some("describe") && fields.len() == 1 {
        return describe(permission);
    }
    let Some(owner) = string("owner") else {
        return invalid();
    };
    if !OWNERS.contains(&owner) {
        return failure("unauthorized");
    }
    let scope = ActionScope {
        namespace: None,
        permission,
    };
    match method {
        Some("actions") if fields.len() == 2 => ws
            .view_actions(owner, scope)
            .map(|catalog| to_json(&catalog.data()))
            .unwrap_or_else(|error| failure(error.code())),
        Some("invoke") if fields.len() == 5 => {
            let (Some(action), Some(id), Some(revision)) =
                (string("action"), string("id"), string("revision"))
            else {
                return invalid();
            };
            let target = SemanticAction {
                action: action.into(),
                id: id.into(),
            };
            match ws.invoke_action(owner, scope, &target, revision) {
                Ok(()) => {
                    // The static fixture already contains the nested listing.
                    drop(ws.take_outbox());
                    json!({"dispatched":true})
                },
                Err(error) => failure(error.code()),
            }
        },
        _ => invalid(),
    }
}

fn main() -> io::Result<()> {
    let permission = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => ActionPermission::Read,
        [flag] if flag == "--operate" => ActionPermission::Operate,
        [flag] if flag == "--help" => {
            println!("{}", describe(ActionPermission::Read));
            return Ok(());
        },
        _ => return Err(io::Error::other("expected --operate or --help")),
    };
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    let mut answered = stdin.is_terminal();
    if answered {
        writeln!(out, "{}", describe(permission))?;
        out.flush()?;
    }
    let (_dir, mut ws) = workspace().map_err(|_| io::Error::other("workspace unavailable"))?;
    for line in stdin.lock().lines() {
        let answer = match serde_json::from_str(&line?) {
            Ok(input) => request(&mut ws, permission, &input),
            Err(_) => failure("invalid_request"),
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
        answered = true;
    }
    if !answered {
        writeln!(out, "{}", describe(permission))?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "actions/tests.rs"]
mod tests;
