//! Paired local-click declarations. Measure the same code path on both
//! sides and reject any difference in the public tree or delivered message.
use {
    moonframe_core::{ActionPermission, ActionScope, Data, SHELL, ViewTree, Workspace},
    serde_json::{Value, json},
    std::{env, fs, time::Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};

// One representative control per task. The surrounding application and
// real provider effects deliberately stay out of this small experiment.
const TASKS: &[(&str, &str, &str)] = &[
    (
        "files.select",
        "src/main.rs",
        r#"ui.row { accessibility_label = "Select main.rs", ui.text "main.rs" }"#,
    ),
    (
        "inbox.open",
        "thread-3",
        r#"ui.item { label = "Ada", badge = "2", detail = "Hello" }"#,
    ),
    (
        "palette.run",
        "build",
        r#"ui.item { label = "Build", detail = "Run project build" }"#,
    ),
    (
        "tabs.select",
        "tab-1",
        r#"ui.row { selected = true, ui.text "Editor" }"#,
    ),
    (
        "settings.reset",
        "theme",
        r#"ui.button { label = "Reset theme", small = true }"#,
    ),
    (
        "table.sort",
        "date",
        r#"ui.column { accessibility_label = "Sort by date", ui.text "Date" }"#,
    ),
    (
        "search.clear",
        "query",
        r#"ui.button { icon = "x", accessibility_label = "Clear search" }"#,
    ),
    (
        "dialog.cancel",
        "export",
        r#"ui.button { label = "Cancel" }"#,
    ),
    (
        "tree.expand",
        "src",
        r#"ui.row { ui.text "Source", ui.badge "12" }"#,
    ),
    (
        "document.save",
        "draft",
        r#"ui.button { label = "Save", tooltip = "Save draft" }"#,
    ),
];

fn source(named: bool) -> String {
    let mut declarations = String::new();
    let mut controls = String::new();
    for (i, (name, id, element)) in TASKS.iter().enumerate() {
        if named {
            controls.push_str(&format!(
                "            ui.action({name:?}, {id:?}, {element}),\n"
            ));
        } else {
            declarations.push_str(&format!(
                "        local a{i} = {{ action = {name:?}, id = {id:?} }}\n"
            ));
            let explicit = element.replacen("{ ", &format!("{{ msg = a{i}, semantic = a{i}, "), 1);
            controls.push_str(&format!("            {explicit},\n"));
        }
    }
    format!(
        r#"return mod {{
    init = function(previous) return previous or {{}} end,
    update = function(_, msg) return msg end,
    view = function()
{declarations}        return ui.column {{
{controls}        }}
    end,
}}
"#
    )
}

struct Trial {
    ws: Workspace,
    _dir: tempfile::TempDir,
    reload_ns: Vec<u128>,
    dispatch_ns: Vec<u128>,
}

impl Trial {
    fn open(source: &str) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("main.luau"), source)?;
        let ws = Workspace::open(dir.path(), false);
        if !ws.problems().is_empty() {
            return Err(format!("invalid fixture: {:?}", ws.problems()).into());
        }
        Ok(Self {
            ws,
            _dir: dir,
            reload_ns: vec![],
            dispatch_ns: vec![],
        })
    }

    fn tree(&self) -> Result<ViewTree> {
        let tree = self
            .ws
            .view_tree(SHELL, &|owner| owner == SHELL, &|_, _| None)?;
        if tree.truncated || !self.ws.problems().is_empty() {
            return Err("incomplete view".into());
        }
        Ok(tree)
    }

    fn run(&mut self, record: bool) -> Result<()> {
        let start = Instant::now();
        self.ws.reload();
        let reload = start.elapsed().as_nanos();
        let mut dispatch = 0;
        for &(name, id, _) in TASKS {
            let catalog = self.ws.view_actions(SHELL, SCOPE)?;
            let item = catalog
                .actions
                .iter()
                .find(|item| item.target.action == name && item.target.id == id)
                .ok_or("missing target")?;
            let start = Instant::now();
            self.ws
                .invoke_action(SHELL, SCOPE, &item.target, &catalog.revision)?;
            dispatch += start.elapsed().as_nanos();
            let state = self
                .ws
                .slot(SHELL)
                .and_then(|slot| slot.state())
                .ok_or("missing state")??;
            if state != Data::map([("action", Data::from(name)), ("id", Data::from(id))])
                || !self.ws.take_outbox().is_empty()
            {
                return Err(format!("unexpected effect for {name}").into());
            }
            self.ws.explain_row(SHELL, &item.target, false)?;
        }
        if record {
            self.reload_ns.push(reload);
            self.dispatch_ns.push(dispatch);
        }
        Ok(())
    }
}

fn paired(samples: usize) -> Result<Value> {
    let explicit = source(false);
    let named = source(true);
    let mut a = Trial::open(&explicit)?;
    let mut b = Trial::open(&named)?;
    let expected = a.tree()?;
    if expected != b.tree()?
        || expected
            .nodes
            .iter()
            .filter(|n| n.semantic.is_some() && !n.name.is_empty())
            .count()
            != TASKS.len()
    {
        return Err(format!("control names or tree differ: {}", expected.lines()).into());
    }
    for i in 0..samples + 3 {
        let order = if i % 2 == 0 {
            [&mut a, &mut b]
        } else {
            [&mut b, &mut a]
        };
        for trial in order {
            trial.run(i >= 3)?;
            if trial.tree()? != expected {
                return Err("draw changed during replay".into());
            }
        }
    }
    let report = |s: &str, t: Trial| json!({"source_bytes":s.len(),"reload_ns":t.reload_ns,"invoke_all_ns":t.dispatch_ns});
    Ok(
        json!({"version":1,"controls":TASKS.len(),"explicit":report(&explicit,a),"named":report(&named,b)}),
    )
}

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("explicit") => print!("{}", source(false)),
        Some("named") => print!("{}", source(true)),
        None => println!("{}", serde_json::to_string_pretty(&paired(50)?)?),
        _ => return Err("usage: authoring [explicit|named]".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_actions_preserve_control_names_and_messages() {
        crate::paired(1).unwrap();
    }
}
