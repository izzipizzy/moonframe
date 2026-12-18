//! The host and the Luau declaration must agree about an argument.
#![allow(clippy::unwrap_used)]

use {
    moonframe_core::{ActionError, ActionPermission, ActionScope, Data, SemanticAction, Workspace},
    std::fs,
    tempfile::TempDir,
};

const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};
const DEMO: &str = include_str!("../../../app/components/demos/tabs.luau");

fn open(source: &str) -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let components = dir.path().join("components");
    fs::create_dir(&components).unwrap();
    fs::write(
        components.join("tabs.luau"),
        include_str!("../../../app/components/tabs.luau"),
    )
    .unwrap();
    fs::write(
        components.join("segmented.luau"),
        include_str!("../../../app/components/segmented.luau"),
    )
    .unwrap();
    fs::write(dir.path().join("main.luau"), source).unwrap();
    let ws = Workspace::open(dir.path(), false);
    (dir, ws)
}

fn target(action: &str, id: &str) -> SemanticAction {
    SemanticAction {
        action: action.into(),
        id: id.into(),
    }
}

fn unknown(report: &Data, key: &str) -> bool {
    matches!(report.get("unknown"), Some(Data::List(fields)) if fields.contains(&Data::from(key)))
}

fn private(report: &Data) {
    assert!(unknown(report, "availability_inputs"));
    assert!(
        report
            .get("declared")
            .unwrap()
            .get("availability_input")
            .is_none()
    );
    let text = format!("{report:?}");
    for hidden in ["pinned", "ledger-api", "harbor-docs", "online", "secret"] {
        assert!(!text.contains(hidden), "{text}");
    }
}

fn inspect(
    ws: &Workspace,
    target: &SemanticAction,
    name: &str,
    value: bool,
    enabled: bool,
) -> String {
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let snapshot = ws.query_action("shell", READ, target).unwrap();
    let rev = snapshot.revision;
    assert_eq!(snapshot.item.disabled, !enabled);
    assert!(!format!("{:?}", snapshot.item).contains(name));
    for grant in [None, Some("other")] {
        private(
            &ws.explain_action("shell", READ, target, &rev, grant)
                .unwrap(),
        );
    }
    private(&ws.explain_row("shell", target, false).unwrap());
    private(&ws.explain_row("shell", target, true).unwrap());
    let report = ws
        .explain_action("shell", READ, target, &rev, Some(name))
        .unwrap();
    assert!(!unknown(&report, "availability_inputs"));
    assert!(unknown(&report, "other_availability_inputs"));
    assert!(unknown(&report, "effect_outcome"));
    let declared = report.get("declared").unwrap();
    assert_eq!(
        declared.get("availability_input"),
        Some(&Data::map([
            ("name", Data::from(name)),
            ("value", Data::Bool(value)),
            ("source", Data::from("guard_argument")),
            ("revision", Data::from(rev.as_str())),
        ]))
    );
    let action = declared.get("action").unwrap();
    assert_eq!(action.get("enabled"), Some(&Data::Bool(enabled)));
    assert!(matches!(action.get("source_line"), Some(Data::Integer(_))));
    assert!(matches!(
        action.get("availability_line"),
        Some(Data::Integer(_))
    ));
    if name == "pinned" {
        let line = DEMO
            .lines()
            .position(|s| s.starts_with("local function can_close"))
            .unwrap()
            + 1;
        assert_eq!(
            action.get("availability_line"),
            Some(&Data::Integer(line as i64))
        );
    }
    for hidden in ["secret", "ledger-api", "harbor-docs"] {
        assert!(!format!("{report:?}").contains(hidden));
    }
    rev
}

#[test]
fn pinned_argument_follows_the_target_through_rotation_and_toggles() {
    let (_dir, mut ws) = open(DEMO);
    let api = target("demo.close", "api");
    let initial = inspect(&ws, &api, "pinned", true, false);
    let foreign = ActionScope {
        namespace: Some("foreign"),
        ..READ
    };
    assert_eq!(
        ws.explain_action("shell", foreign, &api, &initial, Some("pinned")),
        Err(ActionError::Unauthorized)
    );
    ws.send("shell", "shell", Data::from("rotate"));
    let state = ws.slot("shell").unwrap().state().unwrap().unwrap();
    let Some(Data::List(tabs)) = state.get("tabs") else {
        panic!("missing tabs")
    };
    assert_eq!(tabs.last().unwrap().get("id"), Some(&Data::from("api")));
    assert_eq!(state.get("selected"), Some(&Data::from("api")));
    let rotated = inspect(&ws, &api, "pinned", true, false);
    assert_eq!(
        ws.explain_action("shell", READ, &api, &initial, Some("pinned")),
        Err(ActionError::Stale)
    );
    ws.send("shell", "shell", Data::from("toggle-pin"));
    assert_eq!(
        ws.explain_action("shell", READ, &api, &rotated, Some("pinned")),
        Err(ActionError::Stale)
    );
    inspect(&ws, &api, "pinned", false, true);
    ws.send("shell", "shell", Data::from("toggle-pin"));
    inspect(&ws, &api, "pinned", true, false);
    inspect(&ws, &target("demo.close", "docs"), "pinned", false, true);
}

// The private capture can keep the button disabled even as its argument changes.
const SYNC: &str = r#"local secret = false
local function can_sync(connected)
    if connected and secret then return true, "available" end
    return false, "unavailable"
end
return mod {
    init = function() return { connected = false } end,
    update = function(state) state.connected = not state.connected end,
    view = function(state, app)
        if app.fail then error("secret") end
        local sync = ui.declare_action {
            action = "sync", id = "one", effects = { "send" },
            available = can_sync, guard_input = "online",
        }
        local button = sync.button(state.connected, ui.button "secret")
        return button
    end,
}"#;

#[test]
fn button_reports_the_actual_argument_even_when_the_result_does_not_change() {
    let (_dir, mut ws) = open(SYNC);
    let sync = target("sync", "one");
    inspect(&ws, &sync, "online", false, false);
    ws.send("shell", "shell", Data::Nil);
    let rev = inspect(&ws, &sync, "online", true, false);
    ws.set_host("fail", Data::Bool(true));
    assert_eq!(
        ws.explain_action("shell", READ, &sync, &rev, Some("online")),
        Err(ActionError::Stale)
    );
}

#[test]
fn grants_cannot_create_evidence_or_transfer_it_to_a_different_target() {
    for (source, id) in [
        (SYNC.replace("guard_input = \"online\",", ""), "one"),
        (
            SYNC.replace(
                "return button",
                "button.semantic = table.clone(button.semantic) return button",
            ),
            "one",
        ),
        (
            SYNC.replace(
                "return button",
                "button.declaration = table.clone(button.declaration) return button",
            ),
            "one",
        ),
        (
            SYNC.replace(
                "return button",
                r#"button.semantic = { action = "sync", id = "other" } return button"#,
            ),
            "other",
        ),
    ] {
        let (_dir, ws) = open(&source);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let sync = target("sync", id);
        let rev = ws.query_action("shell", READ, &sync).unwrap().revision;
        private(
            &ws.explain_action("shell", READ, &sync, &rev, Some("online"))
                .unwrap(),
        );
    }
}

#[test]
fn reject_non_boolean_or_unbounded_inputs_and_mutated_evidence() {
    for source in [
        SYNC.replace("sync.button(state.connected", "sync.button(state"),
        SYNC.replace("online", &"a".repeat(65)),
        SYNC.replace("online", "private.path"),
        SYNC.replace(
            "return button",
            "button.declaration.reason = 'saving' return button",
        ),
    ] {
        let (_dir, ws) = open(&source);
        assert!(!ws.problems().is_empty(), "{source}");
    }
}

#[test]
fn repeated_inspection_is_read_only() {
    use std::time::Instant;
    let (_dir, ws) = open(DEMO);
    let api = target("demo.close", "api");
    let initial = ws.query_action("shell", READ, &api).unwrap();
    let mut times = [Vec::new(), Vec::new()];
    for round in 0..80 {
        for step in 0..2 {
            let index = (round + step) % 2;
            let grant = (index == 1).then_some("pinned");
            let start = Instant::now();
            let report = ws
                .explain_action("shell", READ, &api, &initial.revision, grant)
                .unwrap();
            let elapsed = start.elapsed();
            assert_eq!(unknown(&report, "availability_inputs"), grant.is_none());
            if round >= 16 {
                times[index].push(elapsed.as_nanos());
            }
        }
    }
    assert_eq!(ws.query_action("shell", READ, &api).unwrap(), initial);
    println!(
        "\nREADS {{\"redacted_ns\":{:?},\"permitted_ns\":{:?}}}",
        times[0], times[1]
    );
}
