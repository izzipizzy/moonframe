//! The questions an agent may ask of a snapshot: list, summarize, select,
//! compare. Pure functions over the shared snapshot; every answer is
//! bounded and no path outside the snapshot's folders is ever looked at.

use {
    super::snapshot::{Folder, Item, Snapshot},
    serde_json::{Map, Value, json},
    std::collections::{BTreeMap, HashMap},
};

pub const DEFAULT_LIMIT: usize = 50;
pub const MOST_LIMIT: usize = 200;
const MOST_NAMES: usize = 1000;
const TOP: usize = 20;

/// The structured filter every list-like tool takes.
#[derive(Default)]
pub struct Filter {
    name_contains: Option<String>,
    extensions: Vec<String>,
    kinds: Vec<String>,
    only: Option<String>,
    min_size: Option<u64>,
    max_size: Option<u64>,
    modified_after: Option<u64>,
    modified_before: Option<u64>,
    hidden: Option<bool>,
}

fn num(v: &Value, key: &str) -> Result<Option<u64>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("`{key}` must be a non-negative integer")),
    }
}

fn strings(v: &Value, key: &str) -> Result<Vec<String>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) if a.len() <= MOST_NAMES => a
            .iter()
            .map(|s| {
                s.as_str()
                    .map(str::to_lowercase)
                    .ok_or_else(|| format!("`{key}` must hold strings"))
            })
            .collect(),
        _ => Err(format!("`{key}` must be a short array of strings")),
    }
}

impl Filter {
    pub fn parse(v: Option<&Value>) -> Result<Self, String> {
        let Some(v) = v.filter(|v| !v.is_null()) else {
            return Ok(Self::default());
        };
        let obj = v.as_object().ok_or("`filter` must be an object")?;
        const KNOWN: &[&str] = &[
            "name_contains",
            "extensions",
            "kinds",
            "type",
            "min_size",
            "max_size",
            "modified_after",
            "modified_before",
            "hidden",
        ];
        if let Some(k) = obj.keys().find(|k| !KNOWN.contains(&k.as_str())) {
            return Err(format!("unknown filter field `{k}`"));
        }
        let only = match v.get("type").and_then(Value::as_str) {
            None => None,
            Some(t @ ("file" | "dir" | "symlink")) => Some(t.to_owned()),
            Some(_) => return Err("`type` is file, dir or symlink".into()),
        };
        Ok(Self {
            name_contains: v
                .get("name_contains")
                .and_then(Value::as_str)
                .map(str::to_lowercase),
            extensions: strings(v, "extensions")?
                .into_iter()
                .map(|e| e.trim_start_matches('.').to_owned())
                .collect(),
            kinds: strings(v, "kinds")?,
            only,
            min_size: num(v, "min_size")?,
            max_size: num(v, "max_size")?,
            modified_after: num(v, "modified_after")?,
            modified_before: num(v, "modified_before")?,
            hidden: v.get("hidden").and_then(Value::as_bool),
        })
    }

    pub fn matches(&self, i: &Item) -> bool {
        if let Some(q) = &self.name_contains
            && !i.name.to_lowercase().contains(q)
        {
            return false;
        }
        if !self.extensions.is_empty()
            && !i
                .ext
                .as_deref()
                .is_some_and(|e| self.extensions.iter().any(|x| x == e))
        {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.contains(&i.kind.to_lowercase()) {
            return false;
        }
        match self.only.as_deref() {
            Some("file") if i.dir => return false,
            Some("dir") if !i.dir => return false,
            Some("symlink") if !i.symlink => return false,
            _ => {},
        }
        if self.min_size.is_some() || self.max_size.is_some() {
            let Some(size) = i.size else {
                return false;
            };
            if self.min_size.is_some_and(|m| size < m) || self.max_size.is_some_and(|m| size > m) {
                return false;
            }
        }
        if self.modified_after.is_some_and(|t| i.modified < t)
            || self.modified_before.is_some_and(|t| i.modified > t)
        {
            return false;
        }
        self.hidden.is_none_or(|h| h == i.hidden)
    }
}

/// The folder a call names (its path as `cabinet_folders` gave it), else
/// the active one.
pub fn folder<'a>(s: &'a Snapshot, path: Option<&str>) -> Result<&'a Folder, String> {
    let want = path.unwrap_or(&s.active);
    let want = if want.len() > 1 {
        want.trim_end_matches('/')
    } else {
        want
    };
    s.folders.iter().find(|f| f.path == want).ok_or_else(|| {
        format!("`{want}` is not a folder the Cabinet is showing; see cabinet_folders")
    })
}

pub fn item_json(folder: &Folder, i: &Item) -> Value {
    let sep = if folder.path.ends_with('/') {
        ""
    } else {
        "/"
    };
    json!({
        "name": i.name,
        "path": format!("{}{sep}{}", folder.path, i.name),
        "type": if i.dir { "dir" } else if i.symlink { "symlink" } else { "file" },
        "is_symlink": i.symlink,
        "hidden": i.hidden,
        "extension": i.ext,
        "kind": i.kind,
        "size": i.size,
        "modified": i.modified,
    })
}

pub fn page(args: &Value) -> Result<(usize, usize), String> {
    let get = |k: &str| -> Result<Option<usize>, String> {
        num(args, k).map(|n| n.map(|n| usize::try_from(n).unwrap_or(usize::MAX)))
    };
    Ok((
        get("offset")?.unwrap_or(0),
        get("limit")?.unwrap_or(DEFAULT_LIMIT).clamp(1, MOST_LIMIT),
    ))
}

fn sorted<'a>(mut rows: Vec<&'a Item>, by: &str, desc: bool) -> Result<Vec<&'a Item>, String> {
    let name = |i: &Item| i.name.to_lowercase();
    match by {
        "name" => rows.sort_by_key(|i| (name(i), i.name.clone())),
        "size" => rows.sort_by_key(|i| (i.size.unwrap_or(0), name(i))),
        "modified" => rows.sort_by_key(|i| (i.modified, name(i))),
        "kind" => rows.sort_by_key(|i| (i.kind.to_lowercase(), name(i))),
        other => {
            return Err(format!(
                "`sort` is name, size, modified or kind, not `{other}`"
            ));
        },
    }
    if desc {
        rows.reverse();
    }
    Ok(rows)
}

fn aggregate(rows: &[&Item]) -> Value {
    let bytes: u64 = rows.iter().filter_map(|i| i.size).sum();
    json!({
        "count": rows.len(),
        "dirs": rows.iter().filter(|i| i.dir).count(),
        "files": rows.iter().filter(|i| !i.dir).count(),
        "total_bytes": bytes,
    })
}

fn paged(
    f: &Folder,
    rows: Vec<&Item>,
    args: &Value,
    extra: Map<String, Value>,
) -> Result<Value, String> {
    let (offset, limit) = page(args)?;
    let by = args.get("sort").and_then(Value::as_str).unwrap_or("name");
    let desc = args
        .get("descending")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let rows = sorted(rows, by, desc)?;
    let total = rows.len();
    let items: Vec<Value> = rows
        .iter()
        .skip(offset)
        .take(limit)
        .map(|i| item_json(f, i))
        .collect();
    let next = (offset + items.len() < total).then_some(offset + items.len());
    let mut out = Map::new();
    out.insert("folder".into(), f.path.clone().into());
    out.insert("total".into(), total.into());
    out.insert("offset".into(), offset.into());
    out.insert("next_offset".into(), next.into());
    out.insert("items".into(), items.into());
    out.extend(extra);
    Ok(Value::Object(out))
}

pub fn folders(s: &Snapshot) -> Value {
    let list: Vec<Value> = s
        .folders
        .iter()
        .map(|f| {
            let all: Vec<&Item> = f.items.iter().collect();
            let mut v = aggregate(&all);
            v["path"] = f.path.clone().into();
            v["active"] = (f.path == s.active).into();
            v["loading"] = f.loading.into();
            v["error"] = f.error.clone().into();
            v["truncated"] = f.truncated.into();
            v
        })
        .collect();
    json!({"updated": s.updated, "active": s.active, "folders": list})
}

pub fn list(s: &Snapshot, args: &Value) -> Result<Value, String> {
    let f = folder(s, args.get("folder").and_then(Value::as_str))?;
    let filter = Filter::parse(args.get("filter"))?;
    let rows = f.items.iter().filter(|i| filter.matches(i)).collect();
    paged(f, rows, args, Map::new())
}

fn top(map: BTreeMap<String, (u64, u64)>) -> Vec<Value> {
    let mut v: Vec<_> = map.into_iter().collect();
    v.sort_by(|a, b| {
        b.1.1
            .cmp(&a.1.1)
            .then(b.1.0.cmp(&a.1.0))
            .then(a.0.cmp(&b.0))
    });
    v.into_iter()
        .take(TOP)
        .map(|(k, (count, bytes))| json!({"name": k, "count": count, "bytes": bytes}))
        .collect()
}

pub fn summary(s: &Snapshot, args: &Value) -> Result<Value, String> {
    let f = folder(s, args.get("folder").and_then(Value::as_str))?;
    let filter = Filter::parse(args.get("filter"))?;
    let rows: Vec<&Item> = f.items.iter().filter(|i| filter.matches(i)).collect();
    let (mut kinds, mut exts) = (BTreeMap::new(), BTreeMap::new());
    for i in &rows {
        let bytes = i.size.unwrap_or(0);
        for (map, key) in [
            (&mut kinds, i.kind.clone()),
            (&mut exts, i.ext.clone().unwrap_or_else(|| "(none)".into())),
        ] {
            let e: &mut (u64, u64) = map.entry(key).or_default();
            e.0 += 1;
            e.1 += bytes;
        }
    }
    let files: Vec<&Item> = rows.iter().copied().filter(|i| !i.dir).collect();
    let brief =
        |v: Vec<&Item>| -> Vec<Value> { v.iter().take(10).map(|i| item_json(f, i)).collect() };
    let mut out = aggregate(&rows);
    out["folder"] = f.path.clone().into();
    out["truncated"] = f.truncated.into();
    out["by_kind"] = top(kinds).into();
    out["by_extension"] = top(exts).into();
    out["largest"] = brief(sorted(files.clone(), "size", true)?).into();
    out["newest"] = brief(sorted(files, "modified", true)?).into();
    Ok(out)
}

/// Chooses entries by exact `names` and/or `filter`; the answer carries
/// the selection's totals and one page of it. Nothing in the app changes.
pub fn select(s: &Snapshot, args: &Value) -> Result<Value, String> {
    let f = folder(s, args.get("folder").and_then(Value::as_str))?;
    let filter = Filter::parse(args.get("filter"))?;
    let names = match args.get("names") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) if a.len() <= MOST_NAMES => Some(
            a.iter()
                .map(|n| n.as_str().ok_or("`names` must hold strings"))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        _ => return Err("`names` must be an array of at most 1000 names".into()),
    };
    if names.is_none() && args.get("filter").is_none_or(Value::is_null) {
        return Err("give `names`, a `filter`, or both".into());
    }
    let rows: Vec<&Item> = f
        .items
        .iter()
        .filter(|i| {
            names.as_ref().is_none_or(|n| n.contains(&i.name.as_str())) && filter.matches(i)
        })
        .collect();
    let missing: Vec<&str> = names
        .iter()
        .flatten()
        .copied()
        .filter(|n| !f.items.iter().any(|i| i.name == *n))
        .take(MOST_LIMIT)
        .collect();
    let mut extra = Map::new();
    extra.insert("selection".into(), aggregate(&rows));
    extra.insert("missing_names".into(), json!(missing));
    paged(f, rows, args, extra)
}

/// Compares two folders of the snapshot by entry name.
pub fn compare(s: &Snapshot, args: &Value) -> Result<Value, String> {
    let a = folder(s, args.get("a").and_then(Value::as_str))?;
    let b = folder(s, args.get("b").and_then(Value::as_str))?;
    let ignore_modified = args
        .get("ignore_modified")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let filter = Filter::parse(args.get("filter"))?;
    let theirs: HashMap<&str, &Item> = b
        .items
        .iter()
        .filter(|i| filter.matches(i))
        .map(|i| (i.name.as_str(), i))
        .collect();
    let (mut only_a, mut changed, mut same) = (Vec::new(), Vec::new(), Vec::new());
    let mut seen = 0usize;
    for i in a.items.iter().filter(|i| filter.matches(i)) {
        match theirs.get(i.name.as_str()) {
            None => only_a.push(i),
            Some(j) => {
                seen += 1;
                let differs = i.dir != j.dir
                    || (!i.dir && i.size != j.size)
                    || (!ignore_modified && !i.dir && i.modified != j.modified);
                if differs {
                    changed.push(i)
                } else {
                    same.push(i)
                }
            },
        }
    }
    let mine: std::collections::HashSet<&str> = a.items.iter().map(|i| i.name.as_str()).collect();
    let mut only_b: Vec<&Item> = b
        .items
        .iter()
        .filter(|i| filter.matches(i))
        .filter(|i| !mine.contains(i.name.as_str()))
        .collect();
    only_b.sort_by(|x, y| x.name.cmp(&y.name));
    let counts = json!({
        "only_in_a": only_a.len(), "only_in_b": only_b.len(),
        "changed": changed.len(), "same": same.len(), "matched": seen,
    });
    let section = args.get("section").and_then(Value::as_str).unwrap_or("all");
    let (offset, limit) = page(args)?;
    let pick = |rows: &[&Item], from: &Folder, other: bool| -> Value {
        rows.iter()
            .skip(offset)
            .take(limit)
            .map(|i| {
                let mut v = item_json(from, i);
                if other && let Some(j) = theirs.get(i.name.as_str()) {
                    v["other"] = json!({"size": j.size, "modified": j.modified,
                                        "type": if j.dir { "dir" } else { "file" }});
                }
                v
            })
            .collect()
    };
    let mut out =
        json!({"a": a.path, "b": b.path, "counts": counts, "offset": offset, "limit": limit});
    let want = |n: &str| section == "all" || section == n;
    if !["all", "only_in_a", "only_in_b", "changed", "same"].contains(&section) {
        return Err("`section` is all, only_in_a, only_in_b, changed or same".into());
    }
    if want("only_in_a") {
        out["only_in_a"] = pick(&only_a, a, false);
    }
    if want("only_in_b") {
        out["only_in_b"] = pick(&only_b, b, false);
    }
    if want("changed") {
        out["changed"] = pick(&changed, a, true);
    }
    if want("same") {
        out["same"] = pick(&same, a, false);
    }
    Ok(out)
}
