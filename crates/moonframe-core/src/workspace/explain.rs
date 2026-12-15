//! On-demand developer inspection. Never serialize state, messages, labels,
//! props, input values or the rest of the tree to explain one control.

use crate::{
    Data, Node, SemanticAction, ViewCause, ViewWork, Workspace, module::Reads,
    workspace::render::BUILT,
};

const MAX_NAMES: usize = 32;
const MAX_NAME_BYTES: usize = 256;
const MAX_VISITS: usize = 50_000;

/// Walk only the owner's built controls. Crossing a mount would mix the
/// child's declarations with the parent's reads and history.
struct Search<'a> {
    left: usize,
    found: Option<&'a Node>,
}

impl<'a> Search<'a> {
    fn visit(&mut self, nodes: &'a [Node], target: &SemanticAction) -> Result<(), String> {
        for node in nodes {
            self.left = self
                .left
                .checked_sub(1)
                .ok_or("row search limit exceeded")?;
            if node.semantic_action() == Some(target) && self.found.replace(node).is_some() {
                return Err("ambiguous semantic row".into());
            }
            match node {
                Node::Stack(stack) => self.visit(&stack.children, target)?,
                Node::Panel(panel) => {
                    self.visit(&panel.actions, target)?;
                    self.visit(&panel.children, target)?;
                },
                Node::Split(split) => {
                    for pane in split.panes.iter().filter(|pane| pane.visible) {
                        self.visit(&pane.children, target)?;
                    }
                },
                Node::Popover(popover) => {
                    self.visit(&popover.anchor, target)?;
                    if popover.open {
                        self.visit(std::slice::from_ref(&popover.content), target)?;
                    }
                },
                Node::Overlay(overlay) if overlay.open => {
                    self.visit(std::slice::from_ref(&overlay.content), target)?;
                },
                Node::List(list) => self.visit(&list.rows, target)?,
                Node::Image(image) => self.visit(&image.overlay, target)?,
                _ => {},
            }
        }
        Ok(())
    }
}

fn known_key(name: &str) -> bool {
    BUILT.contains(&name) || name == "files"
}

fn names<'a>(
    values: impl ExactSizeIterator<Item = &'a String>,
    allowed: impl Fn(&str) -> bool,
) -> (Data, bool) {
    let count = values.len();
    let kept: Vec<_> = values
        .take(MAX_NAMES)
        .filter(|value| value.len() <= MAX_NAME_BYTES && allowed(value))
        .map(|value| Data::from(value.as_str()))
        .collect();
    let omitted = kept.len() != count;
    (Data::List(kept), omitted)
}

fn cause_text(cause: &ViewCause, private: bool) -> Data {
    if let ViewCause::App { key, revision } = cause
        && (key.len() > MAX_NAME_BYTES || !(private || known_key(key)))
    {
        return Data::from(format!("app key changed (revision {revision})"));
    }
    Data::from(cause.to_string())
}

impl Workspace {
    /// Explain a unique semantic control in one owner's last built view.
    /// Developer hosts must authorize inspection before calling. With
    /// `include_private`, include the module path and arbitrary class and
    /// read names. Neither mode returns IDs, messages or state. Enable
    /// [Workspace::trace_view] beforehand for the latest work sample.
    pub fn explain_row(
        &self,
        owner: &str,
        target: &SemanticAction,
        include_private: bool,
    ) -> Result<Data, String> {
        let slot = self.slot(owner).ok_or("missing row owner")?;
        let root = slot.view().ok_or("owner has no drawn view")?;
        let mut search = Search {
            left: MAX_VISITS,
            found: None,
        };
        search.visit(std::slice::from_ref(root), target)?;
        let (look, selected, disabled) = match search.found {
            Some(Node::Stack(stack)) => (&stack.look, stack.selected, false),
            Some(Node::Item(item)) => (&item.look, item.selected, false),
            Some(Node::Button(button)) => (&button.look, false, button.disabled),
            _ => return Err("semantic row missing from built view".into()),
        };

        let (classes, classes_omitted) = names(look.class.iter(), |name| {
            include_private
                || matches!(
                    name,
                    "selected" | "tree-row" | "tree-selected" | "tree-ignored"
                )
        });
        let (reads, reads_omitted) = match &slot.reads {
            Reads::All => (Data::from("all"), false),
            Reads::Keys(keys) => names(keys.iter(), |name| include_private || known_key(name)),
        };
        let last_event = slot.view_history().last().map(|sample| {
            let (kind, cause) = match &sample.work {
                ViewWork::Update => ("update", Data::Nil),
                ViewWork::Draw(cause) => ("draw", cause_text(cause, include_private)),
            };
            Data::map([
                ("kind", Data::from(kind)),
                ("cause", cause),
                ("succeeded", Data::Bool(sample.succeeded)),
            ])
        });
        let source = slot
            .source()
            .and_then(|path| path.to_str())
            .filter(|path| include_private && path.len() <= 4096);
        let observed = Data::map([
            ("selected", Data::Bool(selected)),
            ("disabled", Data::Bool(disabled)),
            (
                "source_line",
                look.line
                    .map_or(Data::Nil, |line| Data::Integer(line.into())),
            ),
            ("module_path", source.map_or(Data::Nil, Data::from)),
            (
                "owner_has_error",
                Data::Bool(slot.error().is_some() || !slot.broken().is_empty()),
            ),
            (
                "draw_cause",
                slot.view_cause()
                    .map_or(Data::Nil, |cause| cause_text(cause, include_private)),
            ),
            ("reads", reads),
            ("reads_omitted", Data::Bool(reads_omitted)),
            ("last_event", last_event.unwrap_or_default()),
        ]);
        Ok(Data::map([
            ("version", Data::Integer(1)),
            ("observed", observed),
            (
                "declared",
                Data::map([
                    ("classes", classes),
                    ("classes_omitted", Data::Bool(classes_omitted)),
                ]),
            ),
            (
                "unknown",
                Data::List(
                    [
                        "selection_predicate",
                        "winning_style",
                        "allocated_bounds",
                        "presentation",
                    ]
                    .into_iter()
                    .map(Data::from)
                    .collect(),
                ),
            ),
        ]))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{Data, SemanticAction, Workspace},
        std::fs,
    };

    #[test]
    fn explain_mounted_row_without_disclosing_values_or_crossing_mounts() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("mods/page")).unwrap();
        fs::write(
            dir.path().join("mods/page/main.luau"),
            r#"return mod {
            init = function() return { secret = "private-state" } end,
            view = function(state, app)
                local selected = app.private_key ~= nil
                local function row()
                    return ui.row { selected = selected, class = "selected private-class",
                        semantic = { action = "pick", id = "/private/id" },
                        msg = "private-msg", ui.text { state.secret } }
                end
                return ui.column {row(), app.duplicate and row()}
            end,
        }"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("main.luau"),
            r#"return mod {view=function()
            return ui.mount {"page", id="one"} end}"#,
        )
        .unwrap();
        let mut ws = Workspace::open(dir.path(), false);
        let target = SemanticAction {
            action: "pick".into(),
            id: "/private/id".into(),
        };
        let owner = "page#one";
        assert!(ws.explain_row("shell", &target, false).is_err());
        let before = ws.explain_row(owner, &target, false).unwrap();
        assert_eq!(
            before.get("observed").unwrap().get("selected"),
            Some(&Data::Bool(false))
        );
        assert_eq!(
            before.get("declared").unwrap().get("classes"),
            Some(&Data::List(vec![Data::from("selected")]))
        );
        assert_eq!(
            before.get("observed").unwrap().get("last_event"),
            Some(&Data::Nil)
        );
        assert!(ws.trace_view(owner, true));
        ws.set_host("private_key", Data::from("private-input"));
        let draws = ws.views_run();
        let safe = ws.explain_row(owner, &target, false).unwrap();
        assert!(!format!("{safe:?}").contains("private"));
        let observed = safe.get("observed").unwrap();
        assert_eq!(observed.get("selected"), Some(&Data::Bool(true)));
        assert_eq!(observed.get("reads_omitted"), Some(&Data::Bool(true)));
        assert_eq!(
            observed.get("last_event").unwrap().get("kind"),
            Some(&Data::from("draw"))
        );
        let local = ws.explain_row(owner, &target, true).unwrap();
        let text = format!("{local:?}");
        assert!(text.contains("private_key") && text.contains("private-class"));
        assert!(text.contains("main.luau"));
        for secret in [
            "private-state",
            "private-msg",
            "private-input",
            "/private/id",
        ] {
            assert!(!text.contains(secret));
        }
        assert_eq!(ws.views_run(), draws);
        ws.set_host("duplicate", Data::Bool(true));
        assert_eq!(
            ws.explain_row(owner, &target, false).unwrap_err(),
            "ambiguous semantic row"
        );
    }

    #[test]
    fn explain_disabled_controls_only_while_built() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("main.luau"),
            r#"return mod { view = function(_, app)
                if app.hidden then return ui.text "empty" end
                return ui.button { "Save", disabled = true, msg = "save",
                    semantic = { action = "doc.save", id = "draft" } }
            end }"#,
        )
        .unwrap();
        let mut ws = Workspace::open(dir.path(), false);
        let target = SemanticAction {
            action: "doc.save".into(),
            id: "draft".into(),
        };
        let report = ws.explain_row("shell", &target, false).unwrap();
        assert_eq!(
            report.get("observed").unwrap().get("disabled"),
            Some(&Data::Bool(true))
        );
        ws.set_host("hidden", Data::Bool(true));
        assert!(ws.explain_row("shell", &target, false).is_err());
    }

    #[test]
    fn explain_name_budget_applies_even_with_private_access() {
        let mut names = vec!["x".repeat(257)];
        names.extend((0..40).map(|n| n.to_string()));
        let (kept, omitted) = crate::workspace::explain::names(names.iter(), |_| true);
        assert!(omitted);
        let Data::List(values) = kept else {
            panic!()
        };
        assert!(values.len() <= 32 && values.iter().all(|s| s.as_str().unwrap().len() <= 256));
    }
}
