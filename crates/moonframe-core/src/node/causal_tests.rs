use {
    crate::{
        ActionError, ActionPermission, ActionScope, CaptureError, CaptureGrant, Data, LayoutHit,
        LayoutObservation, SHELL, SemanticAction, StyleTier, Workspace,
        perf::{ProviderInput, ProviderRevision},
    },
    std::{fs, time::Instant},
};

const READ: ActionScope<'static> = ActionScope {
    namespace: None,
    permission: ActionPermission::Read,
};

fn target(action: &str, id: &str) -> SemanticAction {
    SemanticAction {
        action: action.into(),
        id: id.into(),
    }
}

#[test]
fn style_provenance_tracks_full_cascade_inline_props_and_inheritance() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("components/chip")).unwrap();
    fs::write(
        dir.path().join("components/chip/main.luau"),
        r#"return component {
            styles = {
                row = { gap = 2, opacity = 0.8 },
                [".tree-row"] = { background = "card", color = "muted-foreground" },
            },
            view = function() return ui.text "chip" end,
        }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("style.luau"),
        r#"return style {
            rules = {
                [".tree-row"] = { background = "secondary", padding = 6 },
                [".tree-row:selected"] = { background = "accent/20", color = "accent" },
                [".tree-row:hover"] = { background = "list-hover" },
                [".tree-row:focus"] = { border_color = "accent" },
            },
        }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            styles = {
                row = { gap = 4 },
                [".tree-row"] = { radius = 6, background = "muted" },
                [".custom"] = { weight = "semibold" },
            },
            view = function()
                return ui.row {
                    class = "tree-row custom",
                    selected = true,
                    padding = "large",
                    style = { opacity = 0.95 },
                    msg = "pick",
                    semantic = { action = "row.pick", id = "a" },
                    ui.text { "Hello", weight = "bold" },
                }
            end,
        }"#,
    )
    .unwrap();

    let ws = Workspace::open(dir.path(), false);
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    let rev = ws.view_actions(SHELL, READ).unwrap().revision;
    let act = target("row.pick", "a");

    // 1. With focus observed true (as Rune provides) and full layout observation:
    let mut obs = LayoutObservation::from_rects("rune", [0., 0., 240., 28.], [0., 0., 240., 28.]);
    obs.focused = Some(true);
    let exp = ws
        .explain_causal(SHELL, READ, &act, &rev, None, true, Some(&obs))
        .unwrap();

    let winner = |prop: &str| {
        exp.style
            .winners
            .iter()
            .find(|w| w.property == prop)
            .unwrap_or_else(|| panic!("missing winner for {prop}: {:?}", exp.style.winners))
    };

    // Mod `row` overrides Component `row` on `gap`.
    assert_eq!(winner("gap").origin.tier, StyleTier::Mod);
    assert_eq!(winner("gap").origin.selector, "row");
    assert_eq!(winner("gap").value, "4px");

    // Mod `.tree-row` sets `radius`.
    assert_eq!(winner("radius").origin.tier, StyleTier::Mod);
    assert_eq!(winner("radius").origin.selector, ".tree-row");

    // Stylesheet `.tree-row:selected` beats Stylesheet `.tree-row` and Mod `.tree-row` on `background` & `color`.
    assert_eq!(winner("background").origin.tier, StyleTier::Stylesheet);
    assert_eq!(winner("background").origin.selector, ".tree-row:selected");
    assert_eq!(winner("background").value, "accent/20");
    assert_eq!(winner("color").origin.tier, StyleTier::Stylesheet);
    assert_eq!(winner("color").origin.selector, ".tree-row:selected");

    // Stylesheet `.tree-row:focus` applies when `focused == Some(true)`.
    assert_eq!(winner("border_color").origin.tier, StyleTier::Stylesheet);
    assert_eq!(winner("border_color").origin.selector, ".tree-row:focus");

    // Mod `.custom` sets `weight`.
    assert_eq!(winner("weight").origin.tier, StyleTier::Mod);
    assert_eq!(winner("weight").origin.selector, ".custom");

    // Inline `style = { opacity = 0.95 }` beats Component `row` `opacity = 0.8`.
    assert_eq!(winner("opacity").origin.tier, StyleTier::Inline);
    assert_eq!(winner("opacity").origin.selector, "style");

    // Prop `padding = "large"` beats Stylesheet `.tree-row` `padding = 6`.
    assert_eq!(winner("padding").origin.tier, StyleTier::Prop);
    assert_eq!(winner("padding").origin.selector, "prop.padding");

    // Hover rule recorded separately and keeps `hover_state` in unknown.
    assert!(
        exp.style
            .hover_rules
            .iter()
            .any(|r| r.selector == ".tree-row:hover")
    );
    assert!(exp.unknown.iter().any(|u| u == "hover_state"));
    assert!(!exp.unknown.iter().any(|u| u == "winning_style"));
    assert!(!exp.unknown.iter().any(|u| u == "allocated_bounds"));
    assert!(!exp.unknown.iter().any(|u| u == "focus_state"));
    assert!(exp.unknown.iter().any(|u| u == "presentation"));

    // 2. Child `ui.text` inherits `color` from selected parent row while its own `weight = "bold"` wins as Prop.
    let root = ws.slot(SHELL).unwrap().view().unwrap();
    let crate::Node::Stack(stack) = root else {
        panic!("expected root stack");
    };
    let text_node = &stack.children[0];
    let child_exp = ws
        .explain_causal_node(SHELL, &rev, text_node, &[root], true, None)
        .unwrap();
    let color = child_exp
        .style
        .winners
        .iter()
        .find(|w| w.property == "color")
        .unwrap();
    assert!(color.inherited);
    assert_eq!(color.origin.selector, ".tree-row:selected");
    assert_eq!(color.value, "accent");
    let weight = child_exp
        .style
        .winners
        .iter()
        .find(|w| w.property == "weight")
        .unwrap();
    assert!(!weight.inherited);
    assert_eq!(weight.origin.tier, StyleTier::Prop);
    assert_eq!(weight.value, "bold");
    // Non-inheritable `background` must NOT leak onto child text.
    assert!(
        !child_exp
            .style
            .winners
            .iter()
            .any(|w| w.property == "background")
    );
    // Without a LayoutObservation, `allocated_bounds` stays unknown.
    assert!(child_exp.unknown.iter().any(|u| u == "allocated_bounds"));
    assert!(child_exp.unknown.iter().any(|u| u == "focus_state"));
}

#[test]
fn causal_redacts_private_classes_keys_and_occluders_when_public() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("style.luau"),
        r#"return style {
            rules = {
                [".secret-row:selected"] = { color = "danger" },
            },
        }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            view = function(_, app)
                return ui.row {
                    class = "selected secret-row",
                    selected = app.secret_flag == true,
                    msg = "secret-msg",
                    semantic = { action = "pick", id = "row-1" },
                    ui.text "Secret label",
                }
            end,
        }"#,
    )
    .unwrap();

    let mut ws = Workspace::open(dir.path(), false);
    assert!(ws.trace_view(SHELL, true));
    ws.set_host("secret_flag", Data::Bool(true));
    let rev = ws.view_actions(SHELL, READ).unwrap().revision;
    let act = target("pick", "row-1");

    let mut obs = LayoutObservation::from_rects("gpui", [0., 0., 100., 20.], [0., 0., 80., 20.]);
    obs.occluded = true;
    obs.occluded_by = Some("overlay.secret-dialog".to_owned());

    let public = ws
        .explain_causal(SHELL, READ, &act, &rev, None, false, Some(&obs))
        .unwrap();
    let serialized = format!("{:?}", public.data());
    for leak in ["secret-row", "secret_flag", "secret-msg", "secret-dialog"] {
        assert!(!serialized.contains(leak), "leaked {leak} in {serialized}");
    }
    assert!(public.style.classes_omitted);
    assert!(
        public
            .style
            .winners
            .iter()
            .any(|w| w.property == "color" && w.origin.selector == ".<private>:selected")
    );
    assert_eq!(public.cause.app_key, None);
    assert_eq!(
        public
            .data()
            .get("observed")
            .unwrap()
            .get("allocated_bounds")
            .unwrap()
            .get("occluded_by"),
        Some(&Data::from("<private>"))
    );
}

#[test]
fn cause_ancestry_binds_provider_revisions_and_rejects_stale_revisions() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            init = function() return { clicks = 0 } end,
            update = function(state, msg)
                if msg == "bump" then state.clicks += 1 end
            end,
            view = function(state, app)
                return ui.button {
                    tostring(state.clicks) .. ":" .. tostring(app.files or 0),
                    msg = "bump",
                    semantic = { action = "counter.bump", id = "main" },
                }
            end,
        }"#,
    )
    .unwrap();

    let mut ws = Workspace::open(dir.path(), false);
    let act = target("counter.bump", "main");

    // Before tracing is enabled, update_ancestry stays honestly unknown.
    let rev0 = ws.view_actions(SHELL, READ).unwrap().revision;
    let untraced = ws
        .explain_causal(SHELL, READ, &act, &rev0, None, true, None)
        .unwrap();
    assert_eq!(untraced.cause.draw_cause_kind, Some("first"));
    assert!(!untraced.cause.history_recorded);
    assert!(untraced.unknown.iter().any(|u| u == "update_ancestry"));

    // Enable tracing, deliver a provider revision, then an update message.
    assert!(ws.trace_view(SHELL, true));
    let provider_rev = ProviderRevision {
        request: 7,
        generation: 3,
    };
    ws.set_host_input(
        "files",
        Data::Integer(42),
        Some(ProviderInput::from(provider_rev)),
    );
    let rev1 = ws.view_actions(SHELL, READ).unwrap().revision;
    let after_provider = ws
        .explain_causal(SHELL, READ, &act, &rev1, None, false, None)
        .unwrap();
    assert_eq!(after_provider.cause.draw_cause_kind, Some("app"));
    assert_eq!(after_provider.cause.app_key.as_deref(), Some("files"));
    assert!(after_provider.cause.history_recorded);
    assert!(
        !after_provider
            .unknown
            .iter()
            .any(|u| u == "update_ancestry")
    );
    assert!(after_provider.cause.ancestry.iter().any(|step| {
        step.kind == "draw"
            && step.cause_kind == Some("app")
            && step.provider_request == Some(7)
            && step.provider_generation == Some(3)
    }));
    assert!(
        after_provider
            .cause
            .provider_inputs
            .iter()
            .any(|dep| { dep.key == "files" && dep.request == 7 && dep.generation == 3 })
    );

    // Old revision is rejected as Stale.
    assert_eq!(
        ws.explain_causal(SHELL, READ, &act, &rev0, None, true, None),
        Err(ActionError::Stale)
    );

    // Send an update message and verify update -> draw ancestry.
    ws.send(SHELL, SHELL, Data::from("bump"));
    let rev2 = ws.view_actions(SHELL, READ).unwrap().revision;
    let after_update = ws
        .explain_causal(SHELL, READ, &act, &rev2, None, true, None)
        .unwrap();
    assert_eq!(after_update.cause.draw_cause_kind, Some("update"));
    let kinds: Vec<&str> = after_update.cause.ancestry.iter().map(|s| s.kind).collect();
    assert!(kinds.ends_with(&["update", "draw"]), "{kinds:?}");
    assert_eq!(
        ws.explain_causal(SHELL, READ, &act, &rev1, None, true, None),
        Err(ActionError::Stale)
    );
}

#[test]
fn explain_causal_hit_resolves_private_layout_hit_and_rejects_stale() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"local MIN = 240
return mod {
    init = function() return 220 end,
    update = function(_, w) return w end,
    styles = {
        [".row-card"] = { background = "card" },
    },
    view = function(w)
        return ui.row {
            class = "row-card",
            layout = ui.width_decision {
                feature = "size", public = true, prop = w,
                constant = "MIN", minimum = MIN,
            },
            ui.text "README.md",
        }
    end,
}"#,
    )
    .unwrap();

    let mut ws = Workspace::open(dir.path(), false);
    let node = ws.slot(SHELL).unwrap().view().unwrap();
    let hit = LayoutHit::record(&ws, SHELL, node).unwrap();
    let grant = CaptureGrant {
        owner: SHELL,
        inputs: &[],
    };
    let obs = LayoutObservation::from_rects("gpui", [0., 0., 220., 24.], [0., 0., 220., 24.]);
    let exp = ws
        .explain_causal_hit(&hit, grant, true, Some(&obs))
        .unwrap();
    assert!(
        exp.style
            .winners
            .iter()
            .any(|w| w.property == "background" && w.origin.selector == ".row-card")
    );
    assert_eq!(
        exp.data()
            .get("declared")
            .unwrap()
            .get("layout")
            .unwrap()
            .get("shown"),
        Some(&Data::Bool(false))
    );
    assert!(!exp.unknown.iter().any(|u| u == "winning_style"));
    assert!(!exp.unknown.iter().any(|u| u == "allocated_bounds"));
    assert!(exp.unknown.iter().any(|u| u == "presentation"));

    // Updating the view invalidates the hit immediately.
    ws.send(SHELL, SHELL, Data::Integer(260));
    assert!(matches!(
        ws.explain_causal_hit(&hit, grant, true, Some(&obs)),
        Err(CaptureError::Stale)
    ));
}

#[test]
fn state_override_matching_resting_value_still_wins_over_earlier_state() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("style.luau"),
        r#"return style {
            rules = {
                [".tree-row"] = { color = "danger" },
                [".tree-row:selected"] = { color = "accent" },
                [".tree-row:focus"] = { color = "danger" },
            },
        }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            view = function()
                return ui.row {
                    class = "tree-row",
                    selected = true,
                    msg = "pick",
                    semantic = { action = "row.pick", id = "1" },
                    ui.text "Active row",
                }
            end,
        }"#,
    )
    .unwrap();

    let ws = Workspace::open(dir.path(), false);
    let rev = ws.view_actions(SHELL, READ).unwrap().revision;
    let act = target("row.pick", "1");
    let mut obs = LayoutObservation::from_rects("gpui", [0., 0., 200., 24.], [0., 0., 200., 24.]);
    obs.focused = Some(true);

    let exp = ws
        .explain_causal(SHELL, READ, &act, &rev, None, true, Some(&obs))
        .unwrap();
    let color = exp
        .style
        .winners
        .iter()
        .find(|w| w.property == "color")
        .expect("color winner");
    assert_eq!(color.origin.selector, ".tree-row:focus");
    assert_eq!(color.value, "danger");
}

#[test]
#[ignore = "micro-benchmark: cargo test --release -p moonframe-core causal_introspection_bench -- --ignored --nocapture"]
fn causal_introspection_bench() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("style.luau"),
        r#"return style {
            rules = {
                row = { padding = 4, gap = 6 },
                [".tree-row"] = { background = "card", radius = 6 },
                [".tree-row:selected"] = { background = "accent/20", color = "accent" },
                [".tree-row:hover"] = { background = "list-hover" },
            },
        }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"return mod {
            init = function() return { selected = 1 } end,
            update = function(state, msg) state.selected = msg end,
            view = function(state)
                local rows = {}
                for i = 1, 64 do
                    table.insert(rows, ui.row {
                        class = "tree-row",
                        selected = i == state.selected,
                        msg = i,
                        semantic = { action = "pick", id = tostring(i) },
                        ui.text { "Row " .. tostring(i) },
                    })
                end
                return ui.column(rows)
            end,
        }"#,
    )
    .unwrap();

    let mut ws = Workspace::open(dir.path(), false);
    let act = target("pick", "1");
    let obs = LayoutObservation::from_rects("rune", [0., 0., 260., 24.], [0., 0., 260., 24.]);

    // 1. Inspection-off view redraw cost (median of 11 batches of 200 updates).
    const UPDATE_BATCH: usize = 200;
    let mut off_runs: Vec<f64> = (0..11)
        .map(|b| {
            let start = Instant::now();
            for i in 0..UPDATE_BATCH {
                ws.send(
                    SHELL,
                    SHELL,
                    Data::Integer(((b * UPDATE_BATCH + i) % 64 + 1) as i64),
                );
            }
            start.elapsed().as_secs_f64() * 1e6 / UPDATE_BATCH as f64
        })
        .collect();
    off_runs.sort_by(f64::total_cmp);

    // 2. On-demand explain_causal cost (median of 11 batches of 200 queries).
    ws.send(SHELL, SHELL, Data::Integer(1));
    let rev = ws.view_actions(SHELL, READ).unwrap().revision;
    const EXPLAIN_BATCH: usize = 200;
    let mut explain_runs: Vec<f64> = (0..11)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..EXPLAIN_BATCH {
                let res = ws
                    .explain_causal(SHELL, READ, &act, &rev, None, false, Some(&obs))
                    .unwrap();
                std::hint::black_box(res.data());
            }
            start.elapsed().as_secs_f64() * 1e6 / EXPLAIN_BATCH as f64
        })
        .collect();
    explain_runs.sort_by(f64::total_cmp);

    println!(
        "inspection_off_update_us={:.2} on_demand_explain_causal_us={:.2}",
        off_runs[off_runs.len() / 2],
        explain_runs[explain_runs.len() / 2]
    );
}
