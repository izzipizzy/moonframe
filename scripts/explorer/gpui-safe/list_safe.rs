//! Additional real-window checks for the archived current-clip candidate.
use {
    crate::{e2e::open, render::list::current::take},
    gpui_kit::{TestAppContext, px},
};

const LIST: &str = r#"
return mod {
    init = function() return { log = "", removed = false } end,
    update = function(state, msg)
        logged(state, msg)
        if msg == "drop" then state.removed = true end
    end,
    styles = { [".leaves"] = { transition = "slide 10s linear" } },
    view = function(state)
        return shell(state, ui.column {
            ui.row { class = "drop", msg = "drop", ui.text "Drop" },
            ui.column { class = "box", height = 100,
                ui.list { count = if state.removed then 63 else 64, row_height = 20,
                    row = function(i)
                        if state.removed and i >= 2 then i += 1 end
                        EXTRA
                        return ui.row { class = `item-{i}`, key = `key-{i}`, height = 20,
                            msg = `click-{i}`, ui.text "plain" }
                    end,
                },
            },
        })
    end,
}
"#;

fn check(case: &str, supported: bool) {
    let entries = take();
    assert!(!entries.is_empty(), "{case}");
    let expected = supported && std::env::var_os("GPUI_CURRENT").is_some();
    for (_, built, native, late) in &entries {
        assert_eq!(*late, expected, "{case} {entries:?}");
        assert!(*built >= 63);
        assert_eq!(
            *native,
            if expected {
                5
            } else {
                *built
            }
        );
    }
    let (_, built, native, late) = entries.last().unwrap();
    eprintln!("checked {case},{built},{native},{late}");
}

#[gpui_kit::test]
fn a_focused_descendant_keeps_keys_outside_the_clip(cx: &mut TestAppContext) {
    let mut window = open(cx, &LIST.replace("EXTRA", r#"
        if i == 40 then
            return ui.row { height = 20,
                ui.row { class = "focus", height = 20, keys = { right = "keep" }, ui.text "Focus" } }
        end"#));
    check("offscreen-keys", false);
    window.wheel("box", 760.);
    window.click("focus");
    window.wheel("box", -760.);
    assert_eq!(window.bounds("item-1").top(), window.bounds("box").top());
    window.keys("right");
    assert_eq!(window.log(), "|keep");
    check("focused-away", false);
}

#[gpui_kit::test]
fn removing_the_only_animated_row_still_draws_its_exit(cx: &mut TestAppContext) {
    let mut window = open(
        cx,
        &LIST.replace(
            "EXTRA",
            r#"
        if i == 2 then
            return ui.row { class = "second leaves", key = "key-2", height = 20, ui.text "Two" }
        end"#,
        ),
    );
    check("transition", false);
    let first = window.bounds("item-1").top();
    window.click("drop");
    assert_eq!(window.bounds("second").top(), first + px(20.));
    assert!(window.bounds("item-3").top() > first + px(30.));
    check("leaving", false);
}

#[gpui_kit::test]
fn buffered_rows_are_checked_before_culling(cx: &mut TestAppContext) {
    for (case, extra) in [
        ("plain", ""),
        (
            "nested-key",
            r#"if i == 64 then return ui.row { ui.row { key = "nested" } } end"#,
        ),
        (
            "state",
            r#"if i == 64 then return ui.text { "text", state = "active" } end"#,
        ),
        (
            "scroll",
            "if i == 64 then return ui.column { scroll = true } end",
        ),
        (
            "input",
            r#"if i == 64 then return ui.input { id = "draft", change = "typed" } end"#,
        ),
        (
            "snapshot-cap",
            r#"
            local children = {}
            for j = 1, 33 do table.insert(children, ui.spacer()) end
            if i > 1 then return ui.row { table.unpack(children) } end"#,
        ),
        ("variable", ""),
    ] {
        let mut source = LIST.replace("EXTRA", extra);
        if case == "variable" {
            source = source.replace(
                "row_height = 20",
                "row_height = function(i) return if i == 64 then 40 else 20 end",
            );
        }
        let mut window = open(cx, &source);
        window.click("item-1");
        assert_eq!(window.log(), "|click-1", "{case}");
        check(case, case == "plain");
    }
}

#[gpui_kit::test]
fn repeated_mounts_exhaust_the_real_frame_budget(cx: &mut TestAppContext) {
    // Each list charges 64 * (one row + 30 children) = 1,984. Mounts 1..25
    // fit. The 26th must run eager to issue the diagnostic and the 27th
    // should never reach List::draw, even when only a single row shows.
    let dir = crate::e2e::folder(
        r#"
return mod {
    view = function()
        local panes = {}
        for i = 1, 27 do table.insert(panes, ui.mount "pane") end
        return ui.column { gap = "none", table.unpack(panes) }
    end,
}
"#,
    );
    let path = dir.path().join("mods/pane");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("main.luau"),
        r#"
return mod {
    view = function()
        return ui.list { count = 64, height = 20, row_height = 20,
            row = function(i)
                local children = {}
                for j = 1, 30 do table.insert(children, ui.spacer()) end
                return ui.row { height = 20, table.unpack(children) }
            end,
        }
    end,
}
"#,
    )
    .unwrap();
    let window = crate::e2e::open_in(cx, dir);
    take();
    window.cx.update(|window, _| window.refresh());
    window.cx.run_until_parked();
    let entries = take();
    let late = entries.iter().filter(|e| e.3).count();
    assert_eq!(entries.len(), 26, "{entries:?}");
    assert_eq!(
        late,
        if std::env::var_os("GPUI_CURRENT").is_some() {
            25
        } else {
            0
        }
    );
    assert!(
        entries
            .iter()
            .all(|(_, built, native, deferred)| *built == 64
                && if *deferred {
                    *native <= 1
                } else {
                    *native == *built
                })
    );
    eprintln!("mounts {},{late},{}", entries.len(), entries.len() - late);
}
