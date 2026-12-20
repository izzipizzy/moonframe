//! One local workspace per process. One JSON object per line on stdin/stdout.
//! No provider processes, editor windows or network services.
use {
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, ActionSubscription, AppLayer, Roots,
        SemanticAction, Workspace,
    },
    moonframe_providers::{from_json, to_json, window_agent::projection_description},
    serde_json::{Value, json},
    std::{
        collections::BTreeMap,
        env, fs,
        io::{self, BufRead, IsTerminal, Read, Write},
        path::Path,
    },
};

#[path = "actions/capture.rs"]
mod capture;

const OWNERS: &[&str] = &["explorer", "looks"];

// The headless host supports the Luau messaging controls. This describes
// its component library, independent of client grants and provider access.
const COMPONENT_FEATURES: &[&str] = &["messaging"];

fn open_app(path: &Path, keep: Vec<String>) -> Workspace {
    let roots = Roots::hosted(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"),
        AppLayer {
            path: path.to_owned(),
            keep,
        },
        vec![],
        None,
    );
    let capabilities = COMPONENT_FEATURES
        .iter()
        .map(|name| ((*name).to_owned(), true))
        .collect();
    Workspace::open_with_capabilities(roots, false, None, capabilities)
}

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
    let mut ws = open_app(dir.path(), vec![
        "explorer".into(),
        "editor".into(),
        "looks".into(),
    ]);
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

fn describe(permission: ActionPermission, session: &Session) -> Value {
    json!({
        "version": 1,
        "owners": session.captures.owners(),
        "component_features": COMPONENT_FEATURES,
        "permission": permission.as_str(),
        "inspection_enabled": session.inspect,
        "capture_enabled": session.captures.enabled,
        "capture": {"requires":"--capture, optionally --app DIR --owner KEY [--input KEY ...] [--once]", "limit":"one saved draw per session, replaced only on success", "returns":"redacted summary, replay checks tree and dependencies"},
        "usage": "Start with --operate to invoke. Send one object per line. Rediscover after a draw.",
        "requests": [
            {"method":"describe"},
            {"method":"revision","owner":"string"},
            {"method":"capture","owner":"string","revision":"string"},
            {"method":"replay","owner":"string","revision":"string"},
            {"method":"release","owner":"string","revision":"string"},
            {"method":"actions","owner":"string"},
            {"method":"projection","owner":"string","revision":"string"},
            {"method":"invoke","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"explain","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"query","owner":"string","action":"string","id":"string"},
            {"method":"subscribe","owner":"string","action":"string","id":"string","revision":"string"},
            {"method":"unsubscribe","owner":"string"}
        ],
        "example": match &session.captures.owner {
            Some(owner) => json!({"method":"revision","owner":owner}),
            None => json!({"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"copy from actions"}),
        },
        "projection": projection_description(permission),
        "explain": {"requires":"--inspect and a current revision","returns":"redacted observations, declarations and unknowns", "guard_input":"optional --guard-input ACTION ID NAME for one --app owner"},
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
        "capture_disabled" => "Start with --capture to enable private component replay.",
        "no_capture" => "Capture a draw first.",
        "denied" => "Capture requires developer access to the owner and its inputs.",
        "broken" => {
            "Check the owner's load and draw errors. Compare required features with component_features in describe."
        },
        "limit" => "Reduce the component or its inputs before capturing.",
        "replay" => "The isolated view failed to render.",
        "inspection_disabled" => "Start with --inspect to enable redacted explanations.",
        "unavailable" => "The workspace cannot explain that control.",
        "stale" => {
            "Use the saved revision for replay or release, otherwise query the current draw."
        },
        "missing" => "List actions to find a currently built target for this owner.",
        "ambiguous" => "Choose a unique action and id pair from actions.",
        "disabled" => "Query again after the control is enabled.",
        "unsupported" => "Choose a supported control or an owner with bounded, replayable inputs.",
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
    guard_input: Option<(SemanticAction, String)>,
    captures: capture::Captures,
    // Only authorized owners can enter. No event queue or saved catalogs.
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
            return describe(permission, self);
        }
        let Some(owner) = string("owner") else {
            return invalid();
        };
        if !self.captures.allows(owner) {
            return failure("unauthorized");
        }
        if let Some(op @ ("revision" | "capture" | "replay" | "release")) = method {
            return self
                .captures
                .request(ws, owner, op, string("revision"), fields.len());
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
        if let (Some("projection"), 3, Some(revision)) = (method, fields.len(), string("revision"))
        {
            return ws
                .semantic_projection(owner, scope, revision)
                .map(|data| to_json(&data))
                .unwrap_or_else(|error| failure(error.code()));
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
                let permitted = self
                    .guard_input
                    .as_ref()
                    .filter(|(allowed, _)| allowed == &target)
                    .map(|(_, name)| name.as_str());
                match ws.explain_action(owner, scope, &target, revision, permitted) {
                    Ok(report) => to_json(&report),
                    Err(ActionError::Unsupported) => failure("unavailable"),
                    Err(error) => failure(error.code()),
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
                // This offline session never delivers provider requests.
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
    mut session: Session,
) -> io::Result<()> {
    if session.inspect {
        for owner in session.captures.owners() {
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
        writeln!(out, "{}", describe(permission, &session))?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut permission = ActionPermission::Read;
    let mut session = Session::default();
    let mut app = None;
    let mut once = false;
    let mut args = env::args().skip(1);
    let usage = || {
        io::Error::other(
            "expected [--operate] [--inspect [--guard-input ACTION ID NAME]] [--app DIR --owner KEY] [--capture [--input KEY ...] [--once]]",
        )
    };
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.starts_with("--"))
                .ok_or_else(usage)
        };
        match arg.as_str() {
            "--operate" => permission = ActionPermission::Operate,
            "--inspect" => session.inspect = true,
            "--guard-input" if session.guard_input.is_none() => {
                let target = SemanticAction {
                    action: value()?,
                    id: value()?,
                };
                session.guard_input = Some((target, value()?));
            },
            "--once" => once = true,
            "--capture" => session.captures.enabled = true,
            "--app" if app.is_none() => app = Some(value()?),
            "--owner" if session.captures.owner.is_none() => {
                session.captures.owner = Some(value()?)
            },
            "--input" => session.captures.inputs.push(value()?),
            "--help" => {
                println!("{}", describe(ActionPermission::Read, &Session::default()));
                return Ok(());
            },
            _ => return Err(usage()),
        }
    }
    if session.guard_input.is_some() && (!session.inspect || app.is_none() || once) {
        return Err(usage());
    }
    if !session.captures.enabled && (once || !session.captures.inputs.is_empty()) {
        return Err(usage());
    }
    let unavailable = || io::Error::other("workspace unavailable");
    let (_dir, mut ws) = match app {
        Some(path)
            if (session.captures.enabled || session.inspect)
                && session.captures.owner.is_some() =>
        {
            let path = Path::new(&path);
            if !path.join("main.luau").is_file() {
                return Err(unavailable());
            }
            (None, open_app(path, vec![]))
        },
        None if !once && session.captures.owner.is_none() && session.captures.inputs.is_empty() => {
            let (dir, ws) = workspace().map_err(|_| unavailable())?;
            (Some(dir), ws)
        },
        _ => return Err(usage()),
    };
    if once {
        let owner = session.captures.owner.as_deref().ok_or_else(usage)?;
        let inputs = session
            .captures
            .inputs
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        return capture::once(&ws, moonframe_core::CaptureGrant {
            owner,
            inputs: &inputs,
        });
    }
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    let answered = stdin.is_terminal();
    if answered {
        writeln!(out, "{}", describe(permission, &session))?;
        out.flush()?;
    }
    serve(stdin.lock(), out, &mut ws, permission, answered, session)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "actions/tests.rs"]
mod tests;
