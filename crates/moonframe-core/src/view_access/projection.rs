//! On-demand semantic hierarchy for an operating client.
use crate::{
    ActionCatalog, ActionError, ActionScope, Data, Workspace,
    view_access::{Flow, Reading, role},
};

impl Workspace {
    /// Version 1 describes only this draw's built public actions. A parent is
    /// the nearest public ancestor's zero-based index in this reply, never a
    /// dispatch reference. Availability describes the control independently
    /// of the caller's permission. Invocation must still check both.
    pub fn semantic_projection(
        &self,
        owner: &str,
        scope: ActionScope<'_>,
        revision: &str,
    ) -> Result<Data, ActionError> {
        if self.action_slot(owner, scope)?.action_revision(owner) != revision {
            return Err(ActionError::Stale);
        }
        let catalog = self.view_actions(owner, scope)?;
        let actions = self.project_actions(&catalog)?;
        Ok(Data::map([
            ("version", Data::Integer(1)),
            ("owner", Data::String(catalog.owner)),
            ("revision", Data::String(catalog.revision)),
            ("permission", Data::from(catalog.permission.as_str())),
            ("coverage", Data::from("built")),
            ("actions", Data::List(actions)),
        ]))
    }

    fn project_actions(&self, catalog: &ActionCatalog) -> Result<Vec<Data>, ActionError> {
        let owner = catalog.owner.as_str();
        if catalog.actions.is_empty() {
            return Ok(Vec::new());
        }
        let mut actions = Vec::with_capacity(catalog.actions.len());

        // Keep the catalog authoritative for budget, ambiguity and click
        // policy. A second walk joins only roles and ancestry, without
        // building another tree of labels, input values or positional refs.
        let reaches = |name: &str| name == owner;
        let reading = Reading::new(&reaches);
        let root = self
            .view_root(owner, &reading)
            .map_err(|_| ActionError::Missing)?;
        let mut ancestors: Vec<(usize, i64)> = Vec::new();
        let complete = self.walk(
            &reading,
            root,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut |_, at, around| {
                while ancestors
                    .last()
                    .is_some_and(|(depth, _)| *depth >= around.len())
                {
                    ancestors.pop();
                }
                let Some(target) = at.node.semantic_action() else {
                    return Flow::Into;
                };
                let Some(listed) = role(at.node, around) else {
                    return Flow::Into;
                };
                let index = actions.len();
                let Some(item) = catalog
                    .actions
                    .get(index)
                    .filter(|item| item.target == *target)
                else {
                    return Flow::Stop;
                };
                let Data::Map(mut fields) = item.data() else {
                    return Flow::Stop;
                };
                let parent = ancestors
                    .last()
                    .map_or(Data::Nil, |(_, i)| Data::Integer(*i));
                fields.insert("parent".into(), parent);
                fields.insert("role".into(), Data::from(listed));
                fields.insert(
                    "available".into(),
                    Data::Bool(item.supported && !item.disabled && !item.ambiguous),
                );
                actions.push(Data::Map(fields));
                ancestors.push((around.len(), index as i64));
                Flow::Into
            },
        );
        if !complete || actions.len() != catalog.actions.len() {
            return Err(ActionError::Stale);
        }
        Ok(actions)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{ActionError, ActionPermission, ActionScope, Data, ListWindow, SHELL, Workspace},
        std::{fs, time::Instant},
    };

    const READ: ActionScope<'static> = ActionScope {
        namespace: None,
        permission: ActionPermission::Read,
    };
    const OPERATE: ActionScope<'static> = ActionScope {
        permission: ActionPermission::Operate,
        ..READ
    };

    fn project(shell: &str, child: Option<&str>) -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("main.luau"), shell).unwrap();
        if let Some(child) = child {
            let path = dir.path().join("mods/private");
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("main.luau"), child).unwrap();
        }
        let ws = Workspace::open(dir.path(), false);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        (dir, ws)
    }

    fn actions(projection: &Data) -> &[Data] {
        let Some(Data::List(rows)) = projection.get("actions") else {
            panic!("no actions in {projection:?}");
        };
        rows
    }

    #[test]
    fn only_public_ancestry_and_catalog_fields_cross_the_owner_boundary() {
        let (_dir, ws) = project(
            r#"return mod {
                init = function() return { path = "/private/state" } end,
                view = function(state)
                    return ui.column {
                        ui.input { value=state.path, id="private-input", change="private-edit" },
                        ui.row { msg=state.path, semantic={action="pick", id="group"},
                            ui.text "private label",
                            ui.column {
                                ui.item { "private title", selected=true, msg="private-message",
                                    semantic={action="pick", id="leaf"} },
                            },
                            ui.mount "private",
                        },
                        ui.column { ui.column {
                            ui.button { "private button", msg="hidden", semantic={action="pick", id="other"} }
                        } },
                    }
                end
            }"#,
            Some(
                r#"return mod {view=function()
                return ui.button {"secret", msg="secret", semantic={action="private", id="/secret/path"}}
            end}"#,
            ),
        );
        let child = ws.view_actions("private", READ).unwrap();
        assert!(child.actions.iter().any(|a| a.target.id == "/secret/path"));
        let catalog = ws.view_actions(SHELL, READ).unwrap();
        let rev = &catalog.revision;
        let draws = ws.views_run();
        let projection = ws.semantic_projection(SHELL, READ, rev).unwrap();
        let entry = |id: &str, role: &str, selected, parent| {
            Data::map([
                ("action", Data::from("pick")),
                ("id", Data::from(id)),
                ("selected", Data::Bool(selected)),
                ("disabled", Data::Bool(false)),
                ("ambiguous", Data::Bool(false)),
                ("supported", Data::Bool(true)),
                ("role", Data::from(role)),
                ("parent", parent),
                ("available", Data::Bool(true)),
            ])
        };
        assert_eq!(
            projection,
            Data::map([
                ("version", Data::Integer(1)),
                ("owner", Data::from(SHELL)),
                ("revision", Data::from(rev.as_str())),
                ("permission", Data::from("read")),
                ("coverage", Data::from("built")),
                (
                    "actions",
                    Data::List(vec![
                        entry("group", "button", false, Data::Nil),
                        entry("leaf", "item", true, Data::Integer(0)),
                        entry("other", "button", false, Data::Nil),
                    ])
                ),
            ])
        );
        let restricted = ActionScope {
            namespace: Some("mini"),
            ..OPERATE
        };
        for owner in [SHELL, "minix:absent"] {
            assert_eq!(
                ws.semantic_projection(owner, restricted, rev),
                Err(ActionError::Unauthorized)
            );
        }
        assert_eq!(
            ws.semantic_projection("mini:absent", restricted, rev),
            Err(ActionError::Missing)
        );
        assert_eq!(
            ws.semantic_projection("private", READ, rev),
            Err(ActionError::Stale)
        );
        assert_eq!(ws.views_run(), draws);
    }

    #[test]
    fn preserves_duplicate_occurrences_and_denies_unavailable_targets() {
        let (_dir, ws) = project(
            r#"return mod {view=function()
            local function button(id, disabled)
                return ui.button {"Hidden", msg="act", disabled=disabled, semantic={action="pick", id=id}}
            end
            return ui.column {
                button("duplicate", false), button("locked", true), button("duplicate", true),
                ui.button {"Hidden", copy="secret", semantic={action="pick", id="copy"}},
                button("ok", false),
            }
        end}"#,
            None,
        );
        let catalog = ws.view_actions(SHELL, OPERATE).unwrap();
        let rev = &catalog.revision;
        let projection = ws.semantic_projection(SHELL, OPERATE, rev).unwrap();
        assert_eq!(projection.get("permission"), Some(&Data::from("operate")));
        let rows = actions(&projection);
        assert_eq!(rows.len(), catalog.actions.len());
        let errors = [
            Some(ActionError::Ambiguous),
            Some(ActionError::Disabled),
            Some(ActionError::Ambiguous),
            Some(ActionError::Unsupported),
            None,
        ];
        assert_eq!(rows.len(), errors.len());
        for ((row, item), error) in rows.iter().zip(&catalog.actions).zip(errors) {
            let Data::Map(fields) = item.data() else {
                panic!()
            };
            for (key, value) in fields {
                assert_eq!(row.get(&key), Some(&value));
            }
            assert_eq!(row.get("available"), Some(&Data::Bool(error.is_none())));
            assert_eq!(
                ws.checked_action_reference(SHELL, OPERATE, &item.target, rev)
                    .err(),
                error
            );
            assert_eq!(
                ws.checked_action_reference(SHELL, READ, &item.target, rev),
                Err(ActionError::Unauthorized)
            );
        }
    }

    #[test]
    fn declared_row_reports_guard_changes_without_exposing_the_declaration() {
        let (_dir, mut ws) = project(
            r#"local choose = ui.declare_action {
                action="demo.choose", id="demo", effects={"reload"},
                available=function(enabled)
                    return enabled, if enabled then "available" else "unavailable"
                end,
            }
            return mod {view=function(_, app)
                if app.closed then return ui.text "private" end
                return choose.row(app.ready == true, ui.row { ui.text "private" })
            end}"#,
            None,
        );
        for ready in [false, true] {
            ws.set_host("ready", Data::Bool(ready));
            let catalog = ws.view_actions(SHELL, READ).unwrap();
            let projection = ws
                .semantic_projection(SHELL, READ, &catalog.revision)
                .unwrap();
            let row = &actions(&projection)[0];
            assert_eq!(row.get("role"), Some(&Data::from("button")));
            assert_eq!(row.get("disabled"), Some(&Data::Bool(!ready)));
            assert_eq!(row.get("available"), Some(&Data::Bool(ready)));
            for key in ["reason", "effects", "line", "declaration", "msg"] {
                assert_eq!(row.get(key), None);
            }
        }
        ws.set_host("closed", Data::Bool(true));
        let rev = ws.view_actions(SHELL, READ).unwrap().revision;
        assert!(actions(&ws.semantic_projection(SHELL, READ, &rev).unwrap()).is_empty());
    }

    #[test]
    fn reorder_rebinds_selection_and_truncation_never_returns_partial_results() {
        let (_dir, mut ws) = project(
            r#"return mod {view=function(_, app)
            local function row(id)
                return ui.row { msg=id, semantic={action="pick",id=id}, selected=id=="a" }
            end
            local rows = if app.reverse then {row("b"), row("a")} else {row("a"), row("b")}
            if app.long then
                for _=1,50 do table.insert(rows, ui.text(string.rep("x",3500))) end
            end
            return ui.column(rows)
        end}"#,
            None,
        );
        let first = ws.view_actions(SHELL, READ).unwrap().revision;
        let before = ws.semantic_projection(SHELL, READ, &first).unwrap();
        assert_eq!(actions(&before)[0].get("id"), Some(&Data::from("a")));
        assert_eq!(actions(&before)[0].get("selected"), Some(&Data::Bool(true)));
        ws.set_host("reverse", Data::Bool(true));
        assert_eq!(
            ws.semantic_projection(SHELL, READ, &first),
            Err(ActionError::Stale)
        );
        let next = ws.view_actions(SHELL, READ).unwrap().revision;
        let after = ws.semantic_projection(SHELL, READ, &next).unwrap();
        assert_eq!(actions(&after), &[
            actions(&before)[1].clone(),
            actions(&before)[0].clone()
        ]);
        ws.set_host("long", Data::Bool(true));
        let rev = ws.slot(SHELL).unwrap().action_revision(SHELL);
        assert_eq!(
            ws.semantic_projection(SHELL, READ, &rev),
            Err(ActionError::Truncated)
        );
    }

    const LIST: &str = r#"return mod {view=function()
        return ui.list {id="private-list", count=10000, row_height=20, row=function(i)
            return ui.row {msg=i, semantic={action="pick", id=tostring(i)}, selected=i==201,
                ui.text { "Private " .. tostring(i) }}
        end}
    end}"#;

    #[test]
    fn projection_tracks_only_built_rows_without_drawing_more() {
        let (_dir, mut ws) = project(LIST, None);
        let first = ws.view_actions(SHELL, READ).unwrap().revision;
        let draws = ws.views_run();
        assert!(ws.set_list_window(SHELL, "private-list", ListWindow {
            start: 200,
            len: 16
        }));
        assert_eq!(
            ws.semantic_projection(SHELL, READ, &first),
            Err(ActionError::Stale)
        );
        let catalog = ws.view_actions(SHELL, READ).unwrap();
        let projection = ws
            .semantic_projection(SHELL, READ, &catalog.revision)
            .unwrap();
        let rows = actions(&projection);
        assert_eq!(rows.len(), catalog.actions.len());
        assert_eq!(rows[0].get("id"), Some(&Data::from("201")));
        assert_eq!(rows[0].get("selected"), Some(&Data::Bool(true)));
        assert!(!format!("{projection:?}").contains("private-list"));
        assert_eq!(ws.views_run(), draws);
    }

    #[test]
    #[ignore = "paired on-demand projection and catalog costs"]
    fn projection_costs() {
        let (_dir, mut ws) = project(LIST, None);
        for len in [16, 128, 512] {
            assert!(ws.set_list_window(SHELL, "private-list", ListWindow { start: 200, len }));
            let catalog = ws.view_actions(SHELL, READ).unwrap();
            assert_eq!(catalog.actions.len(), len);
            let rev = &catalog.revision;
            let measure = |projection: bool| {
                let start = Instant::now();
                let data = if projection {
                    ws.semantic_projection(SHELL, READ, rev).unwrap()
                } else {
                    ws.view_actions(SHELL, READ).unwrap().data()
                };
                let ns = start.elapsed().as_nanos();
                assert_eq!(actions(&data).len(), len);
                ns
            };
            for i in 0..110 {
                let (catalog_ns, projection_ns) = if i % 2 == 0 {
                    (measure(false), measure(true))
                } else {
                    let projection_ns = measure(true);
                    (measure(false), projection_ns)
                };
                if i >= 10 {
                    println!("sample,{len},{i},{catalog_ns},{projection_ns}");
                }
            }
        }
    }
}
