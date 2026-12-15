//! One local workspace per process. One JSON object per line on stdin/stdout.
//! No provider processes, editor windows or network services.
use {
    moonframe_core::{
        ActionPermission, ActionScope, ActionSubscription, AppLayer, Roots, SemanticAction,
        Workspace,
    },
    moonframe_providers::{from_json, to_json},
    serde_json::{Value, json},
    std::{
        collections::BTreeMap,
        env, fs,
        io::{self, BufRead, IsTerminal, Read, Write},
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

fn describe(permission: ActionPermission, inspect: bool) -> Value {
    json!({
        "version": 1,
        "owners": OWNERS,
        "permission": permission.as_str(),
        "inspection_enabled": inspect,
        "usage": "Start with --operate to invoke. Send one object per line. Rediscover after a draw.",
        "requests": [
            {"method":"describe"},
            {"method":"actions","owner":"string"},
            {"method":"invoke","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"explain","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"query","owner":"string","action":"string","id":"string"},
            {"method":"subscribe","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"unsubscribe","owner":"string"}
        ],
        "example": {"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"copy from actions"},
        "explain": {"requires":"--inspect and a current revision","returns":"redacted observations, declarations and unknowns"},
        "invoke": {"requires":"operate","effect":"dispatch a local click, external effects stay offline"},
        "query": {"requires":"read or operate","returns":"owner, permission, revision and one unique item"},
        "subscribe": {
            "requires":"read or operate and a current revision from query or actions",
            "limit":"one target per owner, unsubscribe before replacing",
            "returns":"initial query result with subscribed=true",
            "changes":"invoke replies include changes only for changed items or terminal errors. Unchanged draws still invalidate revisions."
        },
        "unsubscribe": {"requires":"read or operate","returns":"unsubscribed=true"},
        "max_line_bytes": MAX_LINE,
        "error": {"code":"string","hint":"string"}
    })
}

fn failure(code: &str) -> Value {
    let hint = match code {
        "unauthorized" => "Use an owner listed by describe. Invocation requires --operate.",
        "inspection_disabled" => "Start with --inspect to enable redacted explanations.",
        "unavailable" => "The workspace cannot explain that control.",
        "stale" => "Query the current target again before subscribing or invoking.",
        "missing" => "List actions to find a currently built target for this owner.",
        "ambiguous" => "Choose a unique action and id pair from actions.",
        "disabled" => "Query again after the control is enabled.",
        "unsupported" => "Choose an item with supported=true.",
        "truncated" => "Reduce the owner's drawn view before retrying.",
        "already_subscribed" => "Unsubscribe this owner before subscribing again.",
        "not_subscribed" => "Subscribe to a target on this owner first.",
        "line_too_long" => "Reduce the request to max_line_bytes from describe.",
        _ => "Send one JSON object matching a request in describe, without extra fields.",
    };
    json!({"error":{"code":code,"hint":hint}})
}

#[derive(Default)]
struct Session {
    inspect: bool,
    // Only keys from OWNERS can enter. No event queue or saved catalogs.
    watches: BTreeMap<String, ActionSubscription>,
}

impl Session {
    fn request(
        &mut self,
        ws: &mut Workspace,
        permission: ActionPermission,
        input: &Value,
    ) -> Value {
        let invalid = || failure("invalid_request");
        let Some(fields) = input.as_object() else {
            return invalid();
        };
        let string = |key: &str| fields.get(key).and_then(Value::as_str);
        let method = string("method");
        if method == Some("describe") && fields.len() == 1 {
            return describe(permission, self.inspect);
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
        if fields.len() == 2 {
            return match method {
                Some("actions") => ws
                    .view_actions(owner, scope)
                    .map(|catalog| to_json(&catalog.data()))
                    .unwrap_or_else(|error| failure(error.code())),
                Some("unsubscribe") if self.watches.remove(owner).is_some() => {
                    json!({"unsubscribed":true})
                },
                Some("unsubscribe") => failure("not_subscribed"),
                _ => invalid(),
            };
        }
        let (Some(action), Some(id)) = (string("action"), string("id")) else {
            return invalid();
        };
        let target = SemanticAction {
            action: action.into(),
            id: id.into(),
        };
        match (method, fields.len(), string("revision")) {
            (Some("explain"), 5, Some(revision)) => {
                if !self.inspect {
                    return failure("inspection_disabled");
                }
                match ws.query_action(owner, scope, &target) {
                    Err(error) => failure(error.code()),
                    Ok(snapshot) if snapshot.revision != revision => failure("stale"),
                    Ok(_) => ws
                        .explain_row(owner, &target, false)
                        .map(|data| to_json(&data))
                        .unwrap_or_else(|_| failure("unavailable")),
                }
            },
            (Some("query"), 4, None) => ws
                .query_action(owner, scope, &target)
                .map(|snapshot| to_json(&snapshot.data()))
                .unwrap_or_else(|error| failure(error.code())),
            (Some("subscribe"), 5, Some(revision)) => {
                if self.watches.contains_key(owner) {
                    return failure("already_subscribed");
                }
                match ws.subscribe_action(owner, scope, &target, revision) {
                    Ok((snapshot, watch)) => {
                        self.watches.insert(owner.into(), watch);
                        let mut reply = to_json(&snapshot.data());
                        reply["subscribed"] = json!(true);
                        reply
                    },
                    Err(error) => failure(error.code()),
                }
            },
            (Some("invoke"), 5, Some(revision)) => {
                if let Err(error) = ws.invoke_action(owner, scope, &target, revision) {
                    return failure(error.code());
                }
                // The static fixture already contains the nested listing.
                drop(ws.take_outbox());
                let mut reply = json!({"dispatched":true});
                let changes = self.after_update(ws, scope);
                if !changes.is_empty() {
                    reply["changes"] = Value::Array(changes);
                }
                reply
            },
            _ => invalid(),
        }
    }

    fn after_update(&mut self, ws: &Workspace, scope: ActionScope<'_>) -> Vec<Value> {
        let mut changes = Vec::new();
        self.watches.retain(|owner, watch| {
            match watch.observe(ws, scope) {
                Ok(Some(snapshot)) => changes.push(to_json(&snapshot.data())),
                Ok(None) => {},
                Err(error) => {
                    let mut ended = failure(error.code());
                    ended["owner"] = json!(owner);
                    ended["subscribed"] = json!(false);
                    changes.push(ended);
                    return false;
                },
            }
            true
        });
        changes
    }
}

// Allow even a fully JSON-escaped 4096-byte ID. Drain an oversized line
// without buffering its tail or treating it as another command.
const MAX_LINE: u64 = 32 * 1024;

fn serve(
    mut input: impl BufRead,
    mut out: impl Write,
    ws: &mut Workspace,
    permission: ActionPermission,
    mut answered: bool,
    inspect: bool,
) -> io::Result<()> {
    let mut session = Session {
        inspect,
        ..Session::default()
    };
    if inspect {
        for owner in OWNERS {
            ws.trace_view(owner, true);
        }
    }
    let mut line = Vec::new();
    loop {
        line.clear();
        let size = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        let answer = if size as u64 > MAX_LINE {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            failure("line_too_long")
        } else {
            match serde_json::from_slice(&line) {
                Ok(value) => session.request(ws, permission, &value),
                Err(_) => failure("invalid_request"),
            }
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
        answered = true;
    }
    if !answered {
        writeln!(out, "{}", describe(permission, inspect))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut permission = ActionPermission::Read;
    let mut inspect = false;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--operate" => permission = ActionPermission::Operate,
            "--inspect" => inspect = true,
            "--help" => {
                println!("{}", describe(ActionPermission::Read, false));
                return Ok(());
            },
            _ => return Err(io::Error::other("expected --operate, --inspect or --help")),
        }
    }
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    let answered = stdin.is_terminal();
    if answered {
        writeln!(out, "{}", describe(permission, inspect))?;
        out.flush()?;
    }
    let (_dir, mut ws) = workspace().map_err(|_| io::Error::other("workspace unavailable"))?;
    serve(stdin.lock(), out, &mut ws, permission, answered, inspect)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "actions/tests.rs"]
mod tests;
