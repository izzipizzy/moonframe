//! Guarded duplicate buttons in a real GPUI test window.

// GPUI records element provenance only in debug builds.
#![cfg(debug_assertions)]

use {
    crate::{
        app::MoonframeApp,
        e2e::{TestAppContext, Window, folder, open, open_in},
        inspect::source_of,
    },
    gpui_kit::{AppContext as _, Bounds, Pixels, Point, point, px, size},
    moonframe_core::{
        ActionError, ActionPermission, ActionScope, CaptureGrant, CapturePicker, Data, SHELL,
        SemanticAction,
    },
    moonframe_providers::to_json,
    serde_json::{Value, json},
    std::{cell::Cell, rc::Rc},
};

const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};

// Same main.luau as moonframe-rune/src/tests/guard_visibility.rs. The extra
// 100 receipts make a wrong button or an unexpected delivery unambiguous.
const SOURCE: &str = include_str!("../../../moonframe-core/fixtures/guard-visibility.luau");

fn target() -> SemanticAction {
    SemanticAction {
        action: "sync".into(),
        id: "project".into(),
    }
}

// GPUI reports the debug representation of the element ID. Use exactly
// the ID used by Place::id, never the order of the two identical labels.
fn accessibility(win: &gpui_kit::Window, key: &str, online: bool) -> Value {
    assert!(win.is_a11y_active());
    let tree: Value = serde_json::from_str(&win.debug_a11y_tree_json().unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let button = |path: &str| {
        let id = format!("{:?}", gpui_kit::ElementId::Name(path.to_owned().into()));
        let mut hits = nodes.values().filter(|node| node["element_id"] == id);
        let node = hits.next().expect("matching accessibility element");
        assert!(hits.next().is_none());
        assert_eq!(node["aria"]["role"], "Button");
        assert_eq!(node["aria"]["label"], "Synchronize");
        let click = node["aria"]["on_action"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|v| v == "Click"));
        json!({
            "element_id": id, "accesskit_id": node["accesskit_id"],
            "role": node["aria"]["role"], "label": node["aria"]["label"], "click": click
        })
    };
    let sync = button(key);
    let other = button("shell/0");
    assert_ne!(sync["accesskit_id"], other["accesskit_id"]);
    assert_eq!(sync["click"], online);
    assert_eq!(other["click"], true);
    json!({"guarded": sync, "other": other})
}

// Only the guarded control draws quads of this size at this position.
// GPUI can split a rounded background into several masked quads.
fn paint_clip(win: &gpui_kit::Window, bounds: Bounds<Pixels>, parent: Bounds<Pixels>) -> Value {
    let scale = win.scale_factor();
    let full = bounds.scale(scale);
    let visible = full.intersect(&parent.scale(scale));
    let mut masks = Vec::new();
    let extent = win
        .painted_quads()
        .into_iter()
        .filter(|q| q.bounds == full)
        .map(|q| {
            let mask = q.content_mask.bounds;
            masks.push([
                mask.left().0,
                mask.top().0,
                mask.size.width.0,
                mask.size.height.0,
            ]);
            q.bounds.intersect(&mask)
        })
        .reduce(|a, b| a.union(&b))
        .expect("guarded button paint");
    assert_eq!(extent, visible);
    json!({
        "scaled_quad_masks": masks,
        "clipped_extent": [extent.left().0, extent.top().0, extent.size.width.0, extent.size.height.0]
    })
}

struct Draw {
    key: String,
    revision: String,
    inside: Point<Pixels>,
    outside: Point<Pixels>,
    evidence: Value,
}

fn rect(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        bounds.left().into(),
        bounds.top().into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    ]
}

// All reads refer to the same completed draw, before any further events.
fn measure(app: &MoonframeApp, win: &gpui_kit::Window, online: bool) -> Draw {
    assert!(app.inspector.picking);
    let ws = &app.workspace;
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let sink = app.inspector.recorded();
    let placed = sink.borrow();
    let action = target();
    let mut hits = placed.iter().filter_map(|node| {
        let (revision, picked) = node.crumb.picked_action.as_deref()?;
        (picked == &action && source_of(node, ws).0 == SHELL).then_some((node, revision))
    });
    let (button, revision) = hits.next().expect("stamped button");
    assert!(hits.next().is_none());
    let parent = button.crumb.parent.as_ref().unwrap();
    let row = placed
        .iter()
        .find(|el| Rc::ptr_eq(&el.crumb, parent))
        .expect("clipping parent");
    let bounds = button.bounds;
    let visible = button.visible;
    assert_eq!(bounds.size.width, px(160.));
    assert_eq!(row.bounds.size, size(px(82.), px(32.)));
    assert_eq!(visible, bounds.intersect(&row.bounds));
    assert_eq!(visible.size.width, px(82.));
    assert!(visible.right() < bounds.right());
    let inside = point(
        visible.left() + visible.size.width * 0.25,
        visible.center().y,
    );
    let outside = point((visible.right() + bounds.right()) * 0.5, inside.y);
    assert!(visible.contains(&inside));
    assert!(bounds.contains(&outside) && !visible.contains(&outside));

    let explain = |input| {
        to_json(
            &ws.explain_action(SHELL, READ, &action, revision, input)
                .unwrap(),
        )
    };
    let private = explain(None);
    assert!(private["declared"].get("availability_input").is_none());
    assert!(
        private["unknown"]
            .as_array()
            .unwrap()
            .contains(&json!("availability_inputs"))
    );
    let report = explain(Some("online"));
    let argument = &report["declared"]["availability_input"];
    assert_eq!(
        argument,
        &json!({"name": "online", "value": online, "revision": revision, "source": "guard_argument"})
    );
    assert_eq!(report["declared"]["action"]["enabled"], online);
    assert_eq!(report["declared"]["action"]["availability_line"], 1);
    assert_eq!(report["observed"]["disabled"], !online);

    let ax = accessibility(win, &button.path, online);
    let paint = paint_clip(win, bounds, row.bounds);
    let evidence = json!({
        "frame": app.inspector.frame(), "key": button.path,
        "owner": SHELL, "action": action.action, "id": action.id, "revision": revision,
        "argument": argument, "declaration": report["declared"]["action"],
        "ungranted_unknown": private["unknown"], "permitted_unknown": report["unknown"],
        "rect": rect(bounds), "parent_rect": rect(row.bounds), "ancestor_clipped_rect": rect(visible),
        "inside": [f32::from(inside.x), f32::from(inside.y)],
        "clipped_out": [f32::from(outside.x), f32::from(outside.y)],
        "paint": paint, "accesskit": ax
    });
    Draw {
        key: button.path.clone(),
        revision: revision.clone(),
        inside,
        outside,
        evidence,
    }
}

fn inspect(w: &mut Window<'_>, online: bool) -> Draw {
    let saved = Rc::new(Cell::new(None));
    let result = saved.clone();
    w.app.update(w.cx, |app, cx| {
        app.workspace.arm_capture(
            CapturePicker::new(
                CaptureGrant {
                    owner: SHELL,
                    inputs: &[],
                },
                move |picked| result.set(Some(picked)),
            )
            .with_action(),
        );
        assert!(!app.inspector.picking);
        app.toggle_inspect(cx);
    });
    w.settle();
    let mut draw = w.cx.update(|win, cx| measure(w.app.read(cx), win, online));
    w.click_at(draw.inside);
    let capture = saved
        .take()
        .expect("completed picker")
        .expect("picked action");
    assert_eq!(capture.owner(), SHELL);
    assert_eq!(capture.revision(), draw.revision);
    let picked = capture.picked_action().expect("picked semantic action");
    assert_eq!(picked, &target());
    draw.evidence["picked"] = json!({
        "owner": capture.owner(), "revision": capture.revision(),
        "action": picked.action, "id": picked.id
    });
    w.app.update(w.cx, |app, cx| {
        assert_eq!(app.inspector.selected.as_ref().unwrap().path, draw.key);
        assert!(!app.inspector.picking);
        // Dismiss the selection card and stop picking before testing the
        // underlying button's own hitbox and click handler.
        app.toggle_inspect(cx);
        app.toggle_inspect(cx);
    });
    w.settle();
    receipts(w, 0);
    draw
}

fn receipts(w: &mut Window<'_>, expected: i64) -> i64 {
    w.cx.read_entity(&w.app, |app, _| {
        let state = app.workspace.slot(SHELL).unwrap().state().unwrap().unwrap();
        let n = state.get("received").and_then(Data::as_i64).unwrap();
        assert_eq!(n, expected);
        n
    })
}

#[gpui_kit::test]
fn one_draw_joins_guard_clip_and_accessibility(cx: &mut TestAppContext) {
    // Replace the harness prelude to keep the exact Rune guard and line numbers.
    let dir = folder("");
    std::fs::write(dir.path().join("main.luau"), SOURCE).unwrap();
    let mut w = open_in(cx, dir);
    w.cx.simulate_scale_factor_change(1.);
    w.cx.simulate_resize(size(px(480.), px(240.)));
    w.cx.simulate_accessibility_activation();
    w.settle();
    w.cx.update(|win, _| {
        assert_eq!(win.scale_factor(), 1.);
        assert_eq!(win.viewport_size(), size(px(480.), px(240.)));
    });
    let blocked = inspect(&mut w, false);
    w.click_at(blocked.outside);
    let blocked_outside = receipts(&mut w, 0);
    w.click_at(blocked.inside);
    let blocked_inside = receipts(&mut w, 0);

    // Advance Luau and inspect the previously committed GPUI tree within one
    // window update. Only request the next frame after checking the gap.
    let stale = w.cx.update(|win, cx| {
        w.app.update(cx, |app, cx| {
            let ws = &mut app.workspace;
            let action = target();
            let previous = ws.query_action(SHELL, READ, &action).unwrap();
            assert_eq!(previous.revision, blocked.revision);
            ws.send(SHELL, SHELL, Data::from("connect"));
            let error = ws
                .explain_action(SHELL, READ, &action, &blocked.revision, Some("online"))
                .unwrap_err();
            assert_eq!(error, ActionError::Stale);
            let current = ws.query_action(SHELL, READ, &action).unwrap();
            assert!(!current.item.disabled);
            let old = accessibility(win, &blocked.key, false);
            assert_eq!(old, blocked.evidence["accesskit"]);
            cx.notify();
            json!({
                "frame": app.inspector.frame(),
                "recorded": blocked.revision, "current": current.revision,
                "accesskit": old, "current_disabled": current.item.disabled,
                "result": error.code()
            })
        })
    });
    w.settle();
    let ready = inspect(&mut w, true);
    assert_eq!(ready.key, blocked.key);
    assert_ne!(ready.revision, blocked.revision);
    assert_eq!(
        ready.evidence["accesskit"]["guarded"]["accesskit_id"],
        blocked.evidence["accesskit"]["guarded"]["accesskit_id"]
    );
    assert_eq!(stale["current"], ready.revision);
    assert_eq!(ready.evidence["rect"], blocked.evidence["rect"]);
    assert_eq!(
        ready.evidence["ancestor_clipped_rect"],
        blocked.evidence["ancestor_clipped_rect"]
    );
    w.click_at(ready.outside);
    let ready_outside = receipts(&mut w, 0);
    w.click_at(ready.inside);
    let ready_inside = receipts(&mut w, 1);
    let evidence = json!({
        "renderer": "GPUI", "scale": 1, "viewport": [480, 240],
        "blocked": blocked.evidence, "before_renderer_commit": stale, "ready": ready.evidence,
        "after_inspection": {
            "blocked_outside": blocked_outside, "blocked_inside": blocked_inside,
            "ready_outside": ready_outside, "ready_inside": ready_inside
        }
    });
    println!("GUARD_VISIBILITY {evidence}");
}

#[gpui_kit::test]
fn explicit_button_dimensions_override_compact_size_and_follow_zoom(cx: &mut TestAppContext) {
    let mut w = open(
        cx,
        r#"
return mod {
    init = function() return {} end,
    update = function(state, msg)
        return state, { { to = "app:zoom", msg = { scale = msg } } }
    end,
    view = function(_, app)
        return ui.column {
            align = "start",
            ui.button {
                "Zoom", small = true, style = { width = 160, height = 44 },
                msg = if app.zoom == 1 then 1.5 else 1,
            },
        }
    end,
}
"#,
    );
    let mut measure = || {
        w.app.update(w.cx, |app, cx| app.toggle_inspect(cx));
        w.settle();
        let bounds = w.app.update(w.cx, |app, cx| {
            let sink = app.inspector.recorded();
            let bounds = sink
                .borrow()
                .iter()
                .find(|node| node.path == "shell/0")
                .unwrap()
                .bounds;
            app.toggle_inspect(cx);
            bounds
        });
        w.settle();
        // Click inside both extended dimensions, beyond the default compact button.
        w.click_at(bounds.bottom_right() - point(px(8.), px(8.)));
        bounds.size
    };
    assert_eq!(measure(), size(px(160.), px(44.)));
    assert_eq!(measure(), size(px(240.), px(66.)));
    assert_eq!(crate::zoom::scale(), 1.);
}
