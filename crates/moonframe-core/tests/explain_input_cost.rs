//! Run this same probe at the base revision (which ignores guard_input) and head.
#![allow(clippy::unwrap_used)]
use {
    moonframe_core::{ActionPermission, ActionScope, Data, SemanticAction, Workspace},
    std::{fs, hint::black_box, time::Instant},
};

#[test]
fn draw_and_explain() {
    let source = r#"local function can_sync(online)
    return online, if online then "available" else "unavailable"
end
return mod {
    init = function() return { online = true } end,
    update = function(state, msg)
        state.online = msg
        return state
    end,
    view = function(state)
        local rows = {}
        for i = 1, 24 do
            local sync = ui.declare_action {
                action = "sync", id = tostring(i), effects = { "send" },
                available = can_sync, guard_input = "online",
            }
            rows[i] = sync.row(state.online, ui.row { ui.text("Sync") })
        end
        return ui.column(rows)
    end,
}"#;
    let scope = ActionScope {
        namespace: None,
        permission: ActionPermission::Read,
    };
    let target = SemanticAction {
        action: "sync".into(),
        id: "24".into(),
    };
    for opt_in in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("main.luau"),
            if opt_in {
                source.to_owned()
            } else {
                source.replace("guard_input = \"online\",", "")
            },
        )
        .unwrap();
        let mut ws = Workspace::open(dir.path(), false);
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let mut draw = Vec::new();
        let mut explain = Vec::new();
        for i in 0..80 {
            let online = i % 2 == 1;
            let start = Instant::now();
            ws.send("shell", "shell", Data::Bool(online));
            let built = Instant::now();
            let snapshot = ws.query_action("shell", scope, &target).unwrap();
            black_box(ws.explain_row("shell", &target, false).unwrap());
            let end = Instant::now();
            assert_eq!(snapshot.item.disabled, !online);
            if i >= 16 {
                draw.push((built - start).as_nanos());
                explain.push((end - built).as_nanos());
            }
        }
        println!(
            "\nSAMPLES {{\"opt_in\":{opt_in},\"draw_ns\":{draw:?},\"query_explain_ns\":{explain:?}}}"
        );
    }
}
