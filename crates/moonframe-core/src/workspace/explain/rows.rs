//! Semantic rows in a stateful component, including its own source chunk.
#![allow(clippy::unwrap_used)]

use {
    crate::{Data, SemanticAction, Workspace},
    std::{fs, time::Instant},
    tempfile::TempDir,
};

const OWNER: &str = "shell/private-menu#one";
const MENU: &str = r#"return component {
    init = function() return { allowed = false, title = "private-state" } end,
    update = function(state, msg)
        state.allowed = msg
        return state
    end,
    build = function(props, state, app)
        local rows = {}
        for i = 1, 9 do
            local id = "private-" .. tostring(i)
            local row = ui.row { class = "private-class", ui.text(state.title) }
            if props and props.typed then
                local pick = ui.declare_action {
                    action = "private.pick", id = id, effects = { "send" },
                    available = function(s)
                        return s.allowed, if s.allowed then "available" else "unavailable"
                    end,
                }
                rows[i] = pick.row(state, row)
            else
                rows[i] = ui.action("private.pick", id, row)
            end
        end
        return ui.column(rows)
    end,
}"#;

fn open(typed: bool) -> (TempDir, Workspace, SemanticAction) {
    let dir = tempfile::tempdir().unwrap();
    let components = dir.path().join("components");
    fs::create_dir(&components).unwrap();
    fs::write(components.join("private-menu.luau"), MENU).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        format!(
            r#"local menu = use "private-menu"
        return mod {{ view = function() return menu {{ id = "one", typed = {typed} }} end }}"#
        ),
    )
    .unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let target = SemanticAction {
        action: "private.pick".into(),
        id: "private-9".into(),
    };
    (dir, ws, target)
}

#[test]
#[ignore = "stateful row timing samples, see plans/seven-3.md"]
fn costs() {
    for typed in [false, true] {
        let (_dir, mut ws, target) = open(typed);
        for i in 0..144 {
            let start = Instant::now();
            ws.send(OWNER, OWNER, Data::Bool(i % 2 == 0));
            let update = start.elapsed();
            let before = ws.views_run();
            let start = Instant::now();
            let report = ws.explain_row(OWNER, &target, false).unwrap();
            let explain = start.elapsed();
            assert_eq!(before, ws.views_run());
            assert_eq!(
                report.get("observed").unwrap().get("disabled"),
                Some(&Data::Bool(typed && i % 2 != 0))
            );
            if i >= 16 {
                println!(
                    "row_ns,{typed},{},{},{}",
                    i - 16,
                    update.as_nanos(),
                    explain.as_nanos()
                );
            }
        }
    }
}

fn unknown(report: &Data, name: &str) -> bool {
    matches!(report.get("unknown"), Some(Data::List(keys)) if keys.contains(&Data::from(name)))
}

#[test]
fn typed_row_reports_current_click_and_owner_sites_without_values() {
    use crate::{ActionError, ActionPermission, ActionScope};
    let (_dir, mut ws, target) = open(true);
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Operate,
    };
    assert!(ws.explain_row(crate::SHELL, &target, false).is_err());
    let old = ws.query_action(OWNER, scope, &target).unwrap().revision;
    for enabled in [false, true] {
        if enabled {
            ws.send(OWNER, OWNER, true.into());
            assert_eq!(
                ws.invoke_action(OWNER, scope, &target, &old),
                Err(ActionError::Stale)
            );
        }
        let snapshot = ws.query_action(OWNER, scope, &target).unwrap();
        assert_eq!(snapshot.item.disabled, !enabled);
        let before = ws.views_run();
        let report = ws.explain_row(OWNER, &target, false).unwrap();
        assert_eq!(ws.views_run(), before);
        let observed = report.get("observed").unwrap();
        let action = report.get("declared").unwrap().get("action").unwrap();
        assert_eq!(observed.get("disabled"), Some(&Data::Bool(!enabled)));
        assert_eq!(action.get("enabled"), Some(&Data::Bool(enabled)));
        let reason = if enabled {
            "available"
        } else {
            "unavailable"
        };
        assert_eq!(action.get("reason"), Some(&Data::from(reason)));
        assert_eq!(
            action.get("effects"),
            Some(&Data::List(vec!["send".into()]))
        );
        for (section, site) in [(action, "ui.declare_action"), (observed, "ui.row")] {
            let line = MENU.lines().position(|line| line.contains(site)).unwrap() + 1;
            assert_eq!(
                section.get("source_line"),
                Some(&Data::Integer(line as i64))
            );
        }
        let line = |part: &str| {
            Data::Integer((MENU.lines().position(|s| s.contains(part)).unwrap() + 1) as i64)
        };
        if enabled {
            assert_eq!(action.get("availability_line"), Some(&Data::Nil));
            assert_eq!(observed.get("display_sites"), Some(&Data::Nil));
        } else {
            assert_eq!(
                action.get("availability_line"),
                Some(&line("available = function"))
            );
            assert_eq!(
                observed.get("display_sites"),
                Some(&Data::map([
                    ("text_owner_lines", Data::List(vec![line("ui.text")])),
                    ("incomplete", Data::Bool(false)),
                ]))
            );
            assert!(unknown(&report, "reason_display"));
        }
        assert!(unknown(&report, "effect_outcome"));
        assert!(!unknown(&report, "availability_reason"));
        assert!(!unknown(&report, "source_line"));
        assert_eq!(observed.get("module_path"), Some(&Data::Nil));
        assert!(!format!("{report:?}").contains("private"));
    }
}

#[test]
fn named_click_does_not_imply_a_guard_or_an_effect() {
    let (_dir, ws, target) = open(false);
    let report = ws.explain_row(OWNER, &target, false).unwrap();
    assert!(report.get("declared").unwrap().get("action").is_none());
    for name in ["availability_reason", "effects", "selection_predicate"] {
        assert!(unknown(&report, name));
    }
    assert_eq!(
        report.get("observed").unwrap().get("disabled"),
        Some(&Data::Bool(false))
    );
}

#[test]
fn helper_sites_belong_to_the_owner_only_while_it_is_on_the_stack() {
    let dir = tempfile::tempdir().unwrap();
    let components = dir.path().join("components");
    fs::create_dir(&components).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"local menu = use "private-menu"
        return mod { view = function() return menu { id = "one" } end }"#,
    )
    .unwrap();
    fs::write(
        components.join("private-menu.luau"),
        r#"local helper = use "private-helper"
        return component {
            update = function(state) return state end,
            build = function()
                return helper {}
            end,
        }"#,
    )
    .unwrap();
    fs::write(
        components.join("private-helper.luau"),
        r#"return component {
        build = function()
            return ui.column {
                ui.declare_action {
                    action = "pick", id = "inline", effects = { "send" },
                    available = function() return false, "unavailable" end,
                }.row({}, ui.row { ui.text "private-label", ui.text "private-reason" }),
                ui.list {
                    id = "items", count = 1, row_height = 20,
                    row = function()
                        local pick = ui.declare_action {
                            action = "pick", id = "deferred", effects = { "send" },
                            available = function() return false, "unavailable" end,
                        }
                        return pick.row({}, ui.row {})
                    end,
                },
            }
        end,
    }"#,
    )
    .unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let explain = |id: &str| {
        ws.explain_row(
            OWNER,
            &SemanticAction {
                action: "pick".into(),
                id: id.into(),
            },
            false,
        )
        .unwrap()
    };
    let inline = explain("inline");
    assert_eq!(
        inline.get("observed").unwrap().get("source_line"),
        Some(&Data::Integer(5))
    );
    // The inline helper has a use site in the owner, but its guard was
    // defined in a different chunk. Neither text establishes the reason.
    assert!(unknown(&inline, "availability_line"));
    assert!(unknown(&inline, "reason_display"));
    assert_eq!(
        inline
            .get("observed")
            .unwrap()
            .get("display_sites")
            .unwrap()
            .get("text_owner_lines"),
        Some(&Data::List(vec![Data::Integer(5)]))
    );
    assert!(!format!("{inline:?}").contains("private"));
    let deferred = explain("deferred");
    assert_eq!(
        deferred.get("observed").unwrap().get("source_line"),
        Some(&Data::Nil)
    );
    let action = deferred.get("declared").unwrap().get("action").unwrap();
    assert_eq!(action.get("source_line"), Some(&Data::Nil));
    assert_eq!(action.get("reason"), Some(&Data::from("unavailable")));
    assert!(unknown(&deferred, "source_line"));
    assert!(unknown(&deferred, "action_source_line"));
    assert!(unknown(&deferred, "availability_line"));
    assert!(!format!("{deferred:?}").contains("private"));
}

#[test]
fn failed_draw_does_not_establish_current_availability() {
    use crate::{ActionError, ActionPermission, ActionScope};
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
        view = function(_, app)
            if app.private_failure then error("private-detail") end
            local pick = ui.declare_action {
                action = "pick", id = "last", effects = { "send" },
                available = function() return false, "unavailable" end,
            }
            return pick.row({}, ui.row { ui.text "private-last" })
        end,
    }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    let target = SemanticAction {
        action: "pick".into(),
        id: "last".into(),
    };
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Read,
    };
    let explain = |ws: &Workspace| ws.explain_row(crate::SHELL, &target, false).unwrap();
    assert!(!unknown(&explain(&ws), "current_availability"));
    ws.set_host("private_failure", true.into());
    assert_eq!(
        ws.query_action(crate::SHELL, scope, &target),
        Err(ActionError::Stale)
    );
    let report = explain(&ws);
    assert_eq!(
        report.get("observed").unwrap().get("owner_has_error"),
        Some(&Data::Bool(true))
    );
    assert!(unknown(&report, "current_availability"));
    let observed = report.get("observed").unwrap();
    let action = report.get("declared").unwrap().get("action").unwrap();
    assert_eq!(observed.get("display_sites"), Some(&Data::Nil));
    assert_eq!(observed.get("source_line"), Some(&Data::Nil));
    assert_eq!(action.get("availability_line"), Some(&Data::Nil));
    assert_eq!(action.get("source_line"), Some(&Data::Nil));
    assert!(!format!("{report:?}").contains("private"));
    ws.set_host("private_failure", false.into());
    assert!(!unknown(&explain(&ws), "current_availability"));
}

#[test]
fn named_guard_is_distinct_from_the_binder_and_cannot_be_copied_as_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.luau");
    let source = r#"local function guard()
        return false, "unavailable"
    end
    local function bind(id)
        local action = ui.declare_action {
            action = "run", id = id, effects = { "send" }, available = guard,
        }
        return action.button({}, ui.button "private-button")
    end
    return mod { view = function()
        local clone = bind("copy")
        clone.declaration = table.clone(clone.declaration)
        clone.declaration.__line = 1
        return ui.column { bind("original"), clone }
    end }"#;
    fs::write(&file, source).unwrap();
    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    // The loaded draw remains the source of truth after an unobserved edit.
    fs::write(file, "-- unrelated edit").unwrap();
    for (id, expected) in [("original", Data::Integer(1)), ("copy", Data::Nil)] {
        let target = SemanticAction {
            action: "run".into(),
            id: id.into(),
        };
        let report = ws.explain_row(crate::SHELL, &target, false).unwrap();
        let action = report.get("declared").unwrap().get("action").unwrap();
        assert_eq!(action.get("availability_line"), Some(&expected));
        assert_eq!(unknown(&report, "availability_line"), expected == Data::Nil);
        assert!(!format!("{report:?}").contains("private"));
    }
}

#[test]
fn sleeping_owner_with_an_unrendered_input_withholds_sites_until_redrawn() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("mods/page")).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
        init = function() return { shown = true } end,
        update = function(s) s.shown = not s.shown end,
        view = function(s) return ui.hsplit {
            ui.pane { ui.text "main" },
            ui.pane { lazy = true, visible = s.shown, ui.mount { "page", id = "lazy" } },
        } end,
    }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("mods/page/main.luau"),
        r#"local pick = ui.declare_action {
        action = "run", id = "one", effects = { "send" },
        available = function() return false, "unavailable" end,
    }
    return mod { view = function(_, app)
        return pick.row({}, ui.row { ui.text(app.private_hint or "private-old") })
    end }"#,
    )
    .unwrap();
    let mut ws = Workspace::open(dir.path(), false);
    let target = SemanticAction {
        action: "run".into(),
        id: "one".into(),
    };
    let check = |ws: &Workspace, stale| {
        let report = ws.explain_row("page#lazy", &target, false).unwrap();
        let action = report.get("declared").unwrap().get("action").unwrap();
        let observed = report.get("observed").unwrap();
        assert_eq!(unknown(&report, "current_availability"), stale);
        assert_eq!(action.get("availability_line") == Some(&Data::Nil), stale);
        assert_eq!(observed.get("display_sites") == Some(&Data::Nil), stale);
        assert!(!format!("{report:?}").contains("private"));
    };
    check(&ws, false);
    ws.send(crate::SHELL, crate::SHELL, Data::Nil);
    ws.set_host("private_hint", Data::from("private-new"));
    check(&ws, true);
    ws.send(crate::SHELL, crate::SHELL, Data::Nil);
    check(&ws, false);
}
