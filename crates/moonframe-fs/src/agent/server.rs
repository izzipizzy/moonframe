//! `moonframe mcp cabinet`: a read-only Model Context Protocol server over
//! stdio (JSON-RPC 2.0, one message a line). It serves the Cabinet's shared
//! snapshot and nothing else: no filesystem access, no shell, no writes.
//! Each call first checks the session's token is still granted.

use {
    super::{
        grant, query,
        snapshot::{MOST_BYTES, Snapshot},
    },
    serde_json::{Value, json},
    std::{
        io::{BufRead, Write},
        path::{Path, PathBuf},
        sync::Arc,
        time::SystemTime,
    },
};

const PROTOCOL: &str = "2025-06-18";
const MOST_LINE: usize = 1 << 20;

const PAGING: &str =
    "`offset`/`limit` page the answer (limit at most 200); `next_offset` is null on the last page.";
const FILTER: &str = "Optional structured filter: {name_contains, extensions: [\"png\"], kinds: [..], type: file|dir|symlink, min_size, max_size (bytes), modified_after, modified_before (epoch seconds), hidden}.";

fn tools() -> Value {
    let folder = json!({"type": "string", "description": "A folder path from cabinet_folders; default the active folder."});
    let filter = json!({"type": "object", "description": FILTER});
    let paging = json!({
        "offset": {"type": "integer", "minimum": 0}, "limit": {"type": "integer", "minimum": 1, "maximum": 200},
        "sort": {"type": "string", "enum": ["name", "size", "modified", "kind"]}, "descending": {"type": "boolean"},
    });
    let mut list_props = json!({"folder": folder, "filter": filter});
    let mut select_props = json!({"folder": folder, "filter": filter,
        "names": {"type": "array", "items": {"type": "string"}, "description": "Exact entry names to choose."}});
    for props in [&mut list_props, &mut select_props] {
        if let (Some(p), Some(extra)) = (props.as_object_mut(), paging.as_object()) {
            p.extend(extra.clone());
        }
    }
    json!([
        {"name": "cabinet_folders", "description": "The folders the user's Cabinet is showing now, with entry counts and total bytes. Read-only; a live view of what the user sees.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "cabinet_list", "description": format!("List entries of a shown folder, sorted, filtered and paged. {PAGING}"),
         "inputSchema": {"type": "object", "properties": list_props}},
        {"name": "cabinet_summary", "description": "Aggregate counts and sizes of a shown folder (optionally filtered): totals, bytes by kind and extension, the largest and newest files.",
         "inputSchema": {"type": "object", "properties": {"folder": folder, "filter": filter}}},
        {"name": "cabinet_select", "description": format!("Choose entries by exact `names` and/or `filter` and get the selection's totals and a page of it. Changes nothing in the app. {PAGING}"),
         "inputSchema": {"type": "object", "properties": select_props}},
        {"name": "cabinet_compare", "description": format!("Compare two shown folders by entry name: entries only in a, only in b, changed (type, size, modified) and same. `section` picks one of all|only_in_a|only_in_b|changed|same; counts always come. {PAGING}"),
         "inputSchema": {"type": "object", "properties": {"a": folder, "b": folder, "section": {"type": "string"},
             "ignore_modified": {"type": "boolean"}, "filter": filter,
             "offset": {"type": "integer", "minimum": 0}, "limit": {"type": "integer", "minimum": 1, "maximum": 200}},
             "required": ["a", "b"]}},
    ])
}

/// Serves one session: reads requests from `input`, writes replies to
/// `out`. On the end of input the session's grant is revoked.
pub fn serve<R: BufRead, W: Write>(
    dir: &Path,
    token: &str,
    mut input: R,
    out: &mut W,
) -> std::io::Result<()> {
    let mut cache = Cache::default();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n =
            std::io::Read::take(&mut input, MOST_LINE as u64 + 1).read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if buf.last() != Some(&b'\n') && n > MOST_LINE {
            // Too long: drop the rest of the line unread.
            loop {
                let mut rest = Vec::new();
                let m = std::io::Read::take(&mut input, MOST_LINE as u64)
                    .read_until(b'\n', &mut rest)?;
                if m == 0 || rest.last() == Some(&b'\n') {
                    break;
                }
            }
            reply(out, &error(Value::Null, -32600, "request too large"))?;
            continue;
        }
        if buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&buf) else {
            reply(out, &error(Value::Null, -32700, "parse error"))?;
            continue;
        };
        if let Some(answer) = handle(dir, token, &mut cache, &msg) {
            reply(out, &answer)?;
        }
    }
    grant::revoke(dir, token);
    Ok(())
}

/// `moonframe mcp cabinet --dir D --token T` on stdin and stdout.
pub fn serve_stdio(dir: Option<PathBuf>, token: Option<String>) -> std::io::Result<()> {
    let (Some(dir), Some(token)) = (dir, token) else {
        return Err(std::io::Error::other("needs --dir and --token"));
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    serve(&dir, &token, stdin.lock(), &mut out)
}

fn reply(out: &mut impl Write, value: &Value) -> std::io::Result<()> {
    writeln!(out, "{value}")?;
    out.flush()
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn handle(dir: &Path, token: &str, cache: &mut Cache, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned()?; // notifications get no answer
    let Some(method) = msg["method"].as_str() else {
        return Some(error(id, -32600, "invalid request"));
    };
    let result = match method {
        "initialize" => json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "moonframe-cabinet", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Read-only view of the folders the user's Cabinet shows. Nothing else on disk is reachable.",
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => call(dir, token, cache, &msg["params"]),
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn fail(text: &str) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

fn call(dir: &Path, token: &str, cache: &mut Cache, params: &Value) -> Value {
    if !grant::check(dir, token) {
        return fail("access to the Cabinet was revoked or never granted");
    }
    let Some(snap) = cache.load(dir) else {
        return fail("the Cabinet is not shared right now");
    };
    let args = params
        .get("arguments")
        .filter(|a| a.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let out = match params["name"].as_str() {
        Some("cabinet_folders") => Ok(query::folders(&snap)),
        Some("cabinet_list") => query::list(&snap, &args),
        Some("cabinet_summary") => query::summary(&snap, &args),
        Some("cabinet_select") => query::select(&snap, &args),
        Some("cabinet_compare") => query::compare(&snap, &args),
        _ => Err("unknown tool".into()),
    };
    match out {
        Ok(v) => {
            json!({"content": [{"type": "text", "text": v.to_string()}], "structuredContent": v})
        },
        Err(e) => fail(&e),
    }
}

/// The snapshot, reread only when its file changed.
#[derive(Default)]
struct Cache {
    stamp: Option<(SystemTime, u64)>,
    snap: Option<Arc<Snapshot>>,
}

impl Cache {
    fn load(&mut self, dir: &Path) -> Option<Arc<Snapshot>> {
        let path = grant::snapshot_path(dir);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MOST_BYTES {
            return None;
        }
        let stamp = (meta.modified().ok()?, meta.len());
        if self.stamp != Some(stamp) || self.snap.is_none() {
            self.snap = Some(Arc::new(Snapshot::decode(&std::fs::read(&path).ok()?)?));
            self.stamp = Some(stamp);
        }
        self.snap.clone()
    }
}
