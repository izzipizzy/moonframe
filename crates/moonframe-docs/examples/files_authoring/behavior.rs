//! Exercise the mounted Files tab, including a stateful reload and key bindings.
use {
    crate::{FILE, Result, populate},
    moonframe_core::{
        Action, ActionPermission, ActionScope, Data, Input, List, ListAnchor, ListScroll,
        ListWindow, Node, SemanticAction, ViewTree, Workspace, with_fields,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{fs, time::Instant},
};

const OWNER: &str = "explorer#files";
const SCOPE: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Operate,
};
const WINDOW: ListWindow = ListWindow { start: 2, len: 4 };
const WIDTHS: &[f64] = &[241., 239., 240., 239.5, 160., 320., 240.];
const FILES: &[(&str, Option<i64>, Option<&str>)] = &[
    ("first.rs", Some(63), Some("63 B")),
    ("second.rs", Some(321), Some("321 B")),
    ("empty.rs", Some(0), Some("0 B")),
    ("main.rs", Some(12000), Some("12 KB")),
    ("README.md", Some(1500000), Some("1.5 MB")),
    ("pending.rs", None, None),
    ("last.rs", Some(750), Some("750 B")),
];

fn files() -> Data {
    let rows = FILES
        .iter()
        .map(|&(name, size, _)| {
            let mut fields = vec![
                ("name", Data::from(name)),
                ("dir", Data::Bool(false)),
                ("ignored", Data::Bool(name == "empty.rs")),
            ];
            if let Some(size) = size {
                fields.push(("size", Data::Integer(size)));
            }
            Data::map(fields)
        })
        .collect();
    Data::map([
        ("root", Data::from("sample")),
        ("path", Data::from("/sample")),
        ("available", Data::Bool(true)),
        ("dirs", Data::map([("", Data::List(rows))])),
    ])
}

fn clean(ws: &Workspace) -> Result<()> {
    if !ws.problems().is_empty() {
        return Err(format!("workspace diagnostics: {:?}", ws.problems()).into());
    }
    Ok(())
}

fn children(ws: &Workspace) -> Result<&[Node]> {
    match ws.slot(OWNER).and_then(|s| s.view()) {
        Some(Node::Stack(frame)) => Ok(&frame.children),
        _ => Err("missing Files frame".into()),
    }
}

fn input(ws: &Workspace) -> Result<&Input> {
    children(ws)?
        .iter()
        .find_map(|n| match n {
            Node::Input(field) if field.id.as_deref() == Some("filter") && !field.disabled => {
                Some(field)
            },
            _ => None,
        })
        .ok_or_else(|| "lost filter input".into())
}

fn key(ws: &mut Workspace, name: &str) -> Result<()> {
    let field = input(ws)?;
    let (_, msg) = field
        .keys
        .iter()
        .find(|(key, _)| key.key == name)
        .ok_or_else(|| format!("missing {name} binding"))?;
    let owner = field.to.clone();
    ws.send(OWNER, owner.as_deref().unwrap_or(OWNER), msg.clone());
    clean(ws)
}

// Exercise the measure action actually attached to the pane. A renderer
// normally caps this strip at 240. Supply larger widths too as a guard.
fn measure(ws: &mut Workspace, width: f64) -> Result<u128> {
    let msg = children(ws)?
        .iter()
        .find_map(|node| {
            let Node::Stack(stack) = node else {
                return None;
            };
            let Action::Send { to: None, msg } = stack.measure.as_ref()? else {
                return None;
            };
            (msg.get("pane") == Some(&Data::Bool(true))
                && stack.frame.max_width.is_none_or(|cap| cap >= 240.))
            .then_some(msg)
        })
        .ok_or("lost usable pane measurement")?;
    let message = with_fields(msg, [("width".to_owned(), Data::Number(width))].into());
    let start = Instant::now();
    ws.send(OWNER, OWNER, message);
    let elapsed = start.elapsed().as_nanos();
    clean(ws)?;
    Ok(elapsed)
}

struct Project {
    dir: tempfile::TempDir,
    ws: Workspace,
    target: SemanticAction,
    anchor: ListAnchor,
}

impl Project {
    fn open(source: &str) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        populate(dir.path(), source)?;
        let mut ws = Workspace::open(dir.path(), false);
        clean(&ws)?;
        ws.set_host("files", files());
        ws.set_list_window(OWNER, "tree", WINDOW);
        ws.set_list_window("explorer", "tree", WINDOW);
        clean(&ws)?;
        ws.trace_view(OWNER, true);
        measure(&mut ws, 239.)?;
        let catalog = ws.view_actions(OWNER, SCOPE)?;
        let target = catalog
            .actions
            .into_iter()
            .find(|item| {
                item.target.action == "explorer.select"
                    && item.target.id == "/sample/main.rs"
                    && !item.selected
            })
            .ok_or("missing main.rs selection action")?
            .target;
        ws.invoke_action(OWNER, SCOPE, &target, &catalog.revision)?;
        let anchor = ws
            .list(OWNER, "tree")
            .and_then(|l| l.row_anchor(WINDOW.start))
            .ok_or("missing list anchor")?;
        let project = Self {
            dir,
            ws,
            target,
            anchor,
        };
        project.validate(None)?;
        Ok(project)
    }

    fn validate(&self, cursor: Option<usize>) -> Result<&List> {
        let ws = &self.ws;
        clean(ws)?;
        let state = ws
            .slot(OWNER)
            .and_then(|slot| slot.state())
            .ok_or("missing state")??;
        if state.get("selected").and_then(Data::as_str) != Some("main.rs")
            || state.get("selectedRoot").and_then(Data::as_str) != Some("/sample")
            || state.get("cursor").and_then(Data::as_i64) != cursor.map(|i| i as i64)
            || input(ws)?.value.as_deref().is_some_and(|s| !s.is_empty())
        {
            return Err("selection, root, cursor or filter changed".into());
        }
        let list = ws.list(OWNER, "tree").ok_or("lost tree list")?;
        let side = ws.list("explorer", "tree").ok_or("lost sidebar")?;
        if side.start != WINDOW.start || side.rows.len() != WINDOW.len || sizes(side)? {
            return Err("sidebar changed its window or gained sizes".into());
        }
        if list.start != WINDOW.start
            || list.rows.len() != WINDOW.len
            || list.count != FILES.len()
            || list.anchor_index(&self.anchor) != Some(WINDOW.start)
            || list.scroll_to.as_ref().map(|s| s.to) != cursor.map(ListScroll::Row)
        {
            return Err("list window, anchor or requested scroll changed".into());
        }
        for (index, node) in WINDOW.range(FILES.len()).zip(&list.rows) {
            let Node::Stack(row) = node else {
                return Err("lost file row".into());
            };
            let target = node.semantic_action().ok_or("missing semantic row")?;
            let selected = cursor.map_or(target == &self.target, |n| n == index + 1);
            if target.id != format!("/sample/{}", FILES[index].0)
                || target.action != "explorer.select"
                || row.selected != selected
                || row.look.class.iter().any(|s| s == "tree-selected") != selected
            {
                return Err(
                    format!("row identity or highlight changed for {}", FILES[index].0).into(),
                );
            }
        }
        Ok(list)
    }

    fn explanation(&self) -> Result<Value> {
        let report = to_json(&self.ws.explain_row(OWNER, &self.target, false)?);
        if report["observed"]["selected"] != true || report["observed"]["owner_has_error"] != false
        {
            return Err("explanation disagrees with highlight".into());
        }
        Ok(report)
    }

    fn tree(&self) -> Result<ViewTree> {
        let tree = self
            .ws
            .view_tree(OWNER, &|name| name == OWNER, &|_, _| None)?;
        if tree.truncated {
            return Err("incomplete tree".into());
        }
        Ok(tree)
    }

    fn keyboard(&mut self) -> Result<()> {
        for _ in 0..4 {
            key(&mut self.ws, "down")?;
        }
        self.validate(Some(4))?;
        Ok(())
    }
}

fn sizes(list: &List) -> Result<bool> {
    let mut labels = 0;
    let mut available = 0;
    for (index, node) in WINDOW.range(FILES.len()).zip(&list.rows) {
        let (name, _, expected) = FILES[index];
        let Node::Stack(row) = node else {
            return Err("missing row".into());
        };
        let text: Vec<_> = row
            .children
            .iter()
            .filter_map(|n| match n {
                Node::Text(t) => Some(t.text.as_str()),
                _ => None,
            })
            .collect();
        if text.first() != Some(&name)
            || text.len() > 2
            || (text.len() == 2 && Some(text[1]) != expected)
        {
            return Err(format!("unexpected labels for {name}: {text:?}").into());
        }
        labels += text.len() - 1;
        available += usize::from(expected.is_some());
    }
    if labels != 0 && labels != available {
        return Err("inconsistent size visibility".into());
    }
    Ok(labels != 0)
}

pub(crate) fn inspect(source: &str) -> Result<Value> {
    let mut project = Project::open(source)?;
    let selected = project.explanation()?;
    project.keyboard()?;
    let keyboard = project.explanation()?;
    let mut shown = vec![];
    for &width in WIDTHS {
        measure(&mut project.ws, width)?;
        shown.push(sizes(project.validate(Some(4))?)?);
    }
    Ok(
        json!({"owner":OWNER,"row":project.target.id,"after_select":selected,
        "after_down":keyboard,"width_messages":WIDTHS,"sizes":shown}),
    )
}

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Original,
    Edited,
}

pub(crate) struct Trial {
    pub(crate) observations: Value,
    pub(crate) timing: Value,
    trees: Vec<ViewTree>,
}

impl Trial {
    pub(crate) fn same_views(&self, other: &Self) -> Result<()> {
        if self.trees != other.trees {
            return Err("public Files tree changed outside the size rule".into());
        }
        Ok(())
    }

    pub(crate) fn equivalent(&self, other: &Self) -> Result<()> {
        self.same_views(other)?;
        if self.observations != other.observations {
            return Err("observations differ across matched runs".into());
        }
        Ok(())
    }

    pub(crate) fn run(starter: &str, candidate: &str, mode: Mode) -> Result<Self> {
        let mut project = Project::open(starter)?;
        if !sizes(project.validate(None)?)? {
            return Err("starter hides sizes".into());
        }
        let selected = project.explanation()?;
        project.keyboard()?;
        let keyboard = project.explanation()?;
        let before = project.ws.take_outbox();
        if before.is_empty() || !project.ws.take_requests().is_empty() {
            return Err("unexpected initial effects".into());
        }
        fs::write(project.dir.path().join(FILE), candidate)?;
        let start = Instant::now();
        project.ws.reload();
        let reload = start.elapsed().as_nanos();
        let at_reload = sizes(project.validate(Some(4))?)?;
        if at_reload != matches!(mode, Mode::Original) {
            return Err(format!(
                "at reload (239 pt) expected size visibility {}, observed {at_reload}",
                matches!(mode, Mode::Original)
            )
            .into());
        }
        if project.ws.take_outbox() != before || !project.ws.take_requests().is_empty() {
            return Err("reload changed provider or host effects".into());
        }
        let mut trees = vec![project.tree()?];
        let mut shown = vec![];
        let mut sending = vec![];
        let mut views = vec![];
        for &width in WIDTHS {
            let from = project.ws.views_run();
            sending.push(measure(&mut project.ws, width)?);
            views.push(project.ws.views_run() - from);
            let visible = sizes(project.validate(Some(4))?)?;
            let expected = matches!(mode, Mode::Original) || width >= 240.;
            if visible != expected {
                return Err(format!(
                    "at {width} pt expected size visibility {expected}, observed {visible}"
                )
                .into());
            }
            shown.push(visible);
            trees.push(project.tree()?);
        }
        key(&mut project.ws, "down")?;
        project.validate(Some(5))?;
        key(&mut project.ws, "up")?;
        project.validate(Some(4))?;
        let after = project.explanation()?;
        // Move the highlight away, then select the original file again.
        // Selection must now survive the same widths without a cursor.
        key(&mut project.ws, "down")?;
        let revision = project.ws.view_actions(OWNER, SCOPE)?.revision;
        project
            .ws
            .invoke_action(OWNER, SCOPE, &project.target, &revision)?;
        for (&width, &expected) in WIDTHS.iter().zip(&shown) {
            measure(&mut project.ws, width)?;
            if sizes(project.validate(None)?)? != expected {
                return Err(format!("size visibility depends on cursor at {width} pt").into());
            }
            trees.push(project.tree()?);
        }
        let clicked = project.explanation()?;
        if !project.ws.take_outbox().is_empty() || !project.ws.take_requests().is_empty() {
            return Err("width or navigation added effects".into());
        }
        let effects = before.iter().map(|(provider, sender, msg)|
            json!({"provider":provider,"sender":sender,"message":to_json(msg)})
        ).collect::<Vec<_>>();
        Ok(Self {
            observations: json!({"width_messages":WIDTHS,"sizes":shown,"selected":project.target.id,
                "list_start":WINDOW.start,"list_len":WINDOW.len,"keyboard_cursor":4,
                "width_view_runs":views,"provider_requests_per_load":effects,
                "selected_observation":selected,"keyboard_observation":keyboard,"after_reload":after,
                "after_reselect":clicked, "at_reload_239":at_reload, "public_trees_checked":trees.len()}),
            timing: json!({"reload_ns":reload,"width_message_ns":sending}),
            trees,
        })
    }
}
