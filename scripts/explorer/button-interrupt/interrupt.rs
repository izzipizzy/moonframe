use crate::e2e::{TestAppContext, Window, open};
use gpui_kit::{
    AppContext as _, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
};
use moonframe_core::{Data, SHELL};
use serde_json::{Value, json};

fn state(w: &mut Window<'_>, step: &str, input: &str, case: &str) -> Value {
    w.settle();
    let (count, disabled, revision) = w.cx.read_entity(&w.app, |app, _| {
        assert!(
            app.workspace.problems().is_empty(),
            "{:?}",
            app.workspace.problems()
        );
        let s = app.workspace.slot(SHELL).unwrap().state().unwrap().unwrap();
        (
            s.get("count").and_then(Data::as_i64).unwrap(),
            s.get("disabled") == Some(&Data::Bool(true)),
            s.get("revision").and_then(Data::as_i64).unwrap(),
        )
    });
    let tree: Value =
        w.cx.update(|win, _| serde_json::from_str(&win.debug_a11y_tree_json().unwrap()).unwrap());
    let nodes = tree["nodes"].as_object().unwrap();
    let (key, target) = nodes
        .iter()
        .find(|(_, n)| n["aria"]["label"] == "Target")
        .unwrap();
    assert!(
        nodes
            .values()
            .any(|n| n["aria"]["label"] == format!("Count {count} Draw {revision}"))
    );
    let click = target["aria"]["on_action"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v == "Click"));
    assert_ne!(click, disabled);
    let obs = json!({"input":input,"case":case,"step":step,"count":count,"disabled":disabled,
        "revision":revision,"id":target["accesskit_id"],"element":target["element_id"],"focus":tree["gpui_focus"]==key.as_str(),
        "click":click,"frame":tree["frame"]["frame_number"]});
    println!("BUTTON {obs}");
    obs
}

fn send(w: &mut Window<'_>, msg: &'static str) {
    w.app.update(w.cx, |app, cx| {
        app.workspace.send(SHELL, SHELL, Data::from(msg));
        cx.notify();
    });
}

fn event(w: &mut Window<'_>, point: Point<Pixels>, input: &str, down: bool) {
    if input == "pointer" {
        if down {
            w.cx.simulate_mouse_down(point, MouseButton::Left, Modifiers::none());
        } else {
            w.cx.simulate_mouse_up(point, MouseButton::Left, Modifiers::none());
        }
    } else {
        let keystroke =
            w.cx.update(|_, cx| Keystroke::parse_with_os("space", cx.platform_info().os).unwrap());
        if down {
            w.cx.simulate_event(KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            });
        } else {
            w.cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
}

fn run(cx: &mut TestAppContext, input: &str, case: &str) {
    let mut w = open(cx, include_str!("main.luau"));
    w.cx.simulate_accessibility_activation();
    w.settle();
    let point = w.bounds("holder").center();
    w.click_at(point);
    if input == "keyboard" {
        // gpui-component prevents mouse-down from transferring focus.
        for _ in 0..6 {
            w.keys("tab");
            let focused = w.cx.update(|win, _| {
                let tree: Value =
                    serde_json::from_str(&win.debug_a11y_tree_json().unwrap()).unwrap();
                let key = tree["gpui_focus"].as_str().unwrap_or_default();
                tree["nodes"][key]["aria"]["label"] == "Target"
            });
            if focused {
                break;
            }
        }
    }
    let observe = |w: &mut Window<'_>, step: &str| state(w, step, input, case);
    let first = observe(&mut w, "seed");
    assert_eq!(first["count"], 1);
    let mut rows = vec![first];
    event(&mut w, point, input, true);
    rows.push(observe(&mut w, "down"));
    send(
        &mut w,
        if case == "interrupt" {
            "disable"
        } else {
            "redraw"
        },
    );
    rows.push(observe(&mut w, "middle"));
    send(&mut w, "enable");
    rows.push(observe(&mut w, "ready"));
    event(&mut w, point, input, false);
    rows.push(observe(&mut w, "up"));
    for name in ["fresh", "repeat"] {
        event(&mut w, point, input, true);
        event(&mut w, point, input, false);
        rows.push(observe(&mut w, name));
    }
    for row in &rows {
        assert_eq!(row["id"], rows[0]["id"]);
        assert_eq!(row["element"], rows[0]["element"]);
        assert_eq!(row["focus"], input == "keyboard");
    }
    assert!(
        rows.windows(2)
            .all(|pair| pair[0]["frame"].as_u64().unwrap() < pair[1]["frame"].as_u64().unwrap())
    );
    assert_eq!(rows[2]["disabled"], case == "interrupt");
    assert_eq!(rows[3]["disabled"], false);
    let n = if case == "interrupt" {
        1
    } else {
        2
    };
    assert_eq!(
        rows.iter()
            .map(|r| r["count"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![1, 1, 1, 1, n, n + 1, n + 2]
    );
}

#[gpui_kit::test]
fn keyboard_interrupt(cx: &mut TestAppContext) {
    run(cx, "keyboard", "interrupt");
}
#[gpui_kit::test]
fn pointer_interrupt(cx: &mut TestAppContext) {
    run(cx, "pointer", "interrupt");
}
#[gpui_kit::test]
fn keyboard_redraw(cx: &mut TestAppContext) {
    run(cx, "keyboard", "redraw");
}
#[gpui_kit::test]
fn pointer_redraw(cx: &mut TestAppContext) {
    run(cx, "pointer", "redraw");
}
