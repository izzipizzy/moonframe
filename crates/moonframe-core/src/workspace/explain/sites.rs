//! Owner call sites on built text, never the text or a guess at its purpose.
use crate::{Data, Node, ReasonDisplay};

const MAX_SITES: usize = 8;
const MAX_NODES: usize = 64;

struct Sites {
    left: usize,
    lines: Vec<Data>,
    incomplete: bool,
    reason: Option<(ReasonDisplay, u32)>,
    invalid_reason: bool,
}

impl Sites {
    // Follow only layout stacks. A nested control, list or mount owns its
    // own content. A helper can stamp one use site on several text nodes.
    fn visit(&mut self, children: &[Node]) {
        for node in children {
            if self.left == 0 {
                self.incomplete = true;
                return;
            }
            self.left -= 1;
            if node.blocks_inherited_pick() {
                self.incomplete = true;
                continue;
            }
            match node {
                Node::Stack(stack) => self.visit(&stack.children),
                Node::Text(text) => {
                    let Some(line) = text.look.line.filter(|&line| line > 0) else {
                        self.incomplete = true;
                        continue;
                    };
                    // Count declarations before deduplicating call sites. A
                    // loop can build several reason texts on the same line.
                    if let Some(key) = text.reason_display {
                        self.invalid_reason |=
                            self.reason.replace((key, line)).is_some() || text.text.is_empty();
                    }
                    let site = Data::Integer(line.into());
                    if self.lines.contains(&site) {
                        continue;
                    }
                    if self.lines.len() == MAX_SITES {
                        self.incomplete = true;
                        return;
                    }
                    self.lines.push(site);
                },
                Node::Icon(_) | Node::Spacer | Node::Divider => {},
                _ => self.incomplete = true,
            }
        }
    }
}

pub(super) fn display(node: &Node) -> (Data, Option<Data>) {
    let Node::Stack(stack) = node else {
        return (Data::Nil, None);
    };
    let mut sites = Sites {
        left: MAX_NODES,
        lines: Vec::new(),
        incomplete: false,
        reason: None,
        invalid_reason: false,
    };
    sites.visit(&stack.children);
    let reason = sites
        .reason
        .filter(|_| !sites.incomplete && !sites.invalid_reason)
        .map(|(key, line)| {
            Data::map([
                ("key", Data::from(key.name())),
                ("source_line", Data::Integer(line.into())),
            ])
        });
    let observed = Data::map([
        ("text_owner_lines", Data::List(sites.lines)),
        ("incomplete", Data::Bool(sites.incomplete)),
    ]);
    (observed, reason)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{
            Data, SHELL, SemanticAction, Workspace,
            workspace::explain::sites::{MAX_NODES, MAX_SITES},
        },
        std::fs,
    };

    #[test]
    fn only_bounded_layout_text_sites_are_returned() {
        for (body, expected) in [
            ("ui.text 'private',\n".repeat(MAX_SITES + 1), MAX_SITES),
            (
                format!("{}ui.text 'private'", "ui.spacer(),".repeat(MAX_NODES)),
                0,
            ),
            (
                "ui.row { msg='nested', ui.text 'private' }, ui.button 'private', ui.text { 'private', copy = 'private' }".into(),
                0,
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let source = r#"local action = ui.declare_action {
                action = "run", id = "one", effects = { "send" },
                available = function() return false, "unavailable" end,
            }
            return mod { view = function()
                return action.row({}, ui.row { BODY })
            end }"#;
            fs::write(dir.path().join("main.luau"), source.replace("BODY", &body)).unwrap();
            let ws = Workspace::open(dir.path(), false);
            assert!(ws.problems().is_empty(), "{:?}", ws.problems());
            let target = SemanticAction {
                action: "run".into(),
                id: "one".into(),
            };
            let report = ws.explain_row(SHELL, &target, false).unwrap();
            let sites = report
                .get("observed")
                .unwrap()
                .get("display_sites")
                .unwrap();
            assert_eq!(sites.get("incomplete"), Some(&Data::Bool(true)));
            assert!(
                matches!(sites.get("text_owner_lines"), Some(Data::List(lines)) if lines.len() == expected)
            );
            assert!(!format!("{report:?}").contains("private"));
        }
    }

    #[test]
    fn reason_tag_requires_a_unique_current_nonempty_text_in_the_disabled_row() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.luau");
        let render = |body: &str| {
            let source = r#"local action = ui.declare_action {
                action = "run", id = "one", effects = { "send" },
                available = function() return false, "unavailable" end,
            }
            local function reason(text)
                return ui.text { text, reason_display = "disabled_reason_prefix" }
            end
            return mod { view = function(_, app)
                if app.private_failure then error("private") end
                return ui.column { reason("private-outside"), action.row({}, ui.row { BODY }) }
            end }"#;
            fs::write(&file, source.replace("BODY", body)).unwrap();
            Workspace::open(dir.path(), false)
        };
        let target = SemanticAction {
            action: "run".into(),
            id: "one".into(),
        };
        let check = |ws: &Workspace, present| {
            let report = ws.explain_row(SHELL, &target, false).unwrap();
            let reason = report.get("declared").unwrap().get("reason_display");
            assert_eq!(reason.is_some(), present, "{report:?}");
            assert!(matches!(report.get("unknown"), Some(Data::List(names))
                if names.contains(&Data::from("reason_display")) != present));
            assert!(!format!("{report:?}").contains("private"));
        };
        let mut ws = render("ui.text 'private', ui.column { reason('private') }");
        check(&ws, true);
        ws.set_host("private_failure", true.into());
        check(&ws, false);
        for body in [
            "ui.text { 'private', class = 'disabled_reason_prefix' }",
            "reason('')",
            "reason('private'), reason('private')",
            "ui.row { msg = 'child', reason('private') }",
            "{type='text', text='private', reason_display='disabled_reason_prefix'}",
        ] {
            let ws = render(body);
            assert!(ws.problems().is_empty(), "{body}: {:?}", ws.problems());
            check(&ws, false);
        }
        check(
            &render(&format!(
                "reason('private'), {}",
                "ui.spacer(),".repeat(MAX_NODES)
            )),
            false,
        );
        for bad in [
            "'private-input'",
            "true",
            "{ key = 'disabled_reason_prefix' }",
        ] {
            let ws = render(&format!("ui.text {{ 'private', reason_display = {bad} }}"));
            assert!(!ws.problems().is_empty(), "accepted {bad}");
        }
    }
}
