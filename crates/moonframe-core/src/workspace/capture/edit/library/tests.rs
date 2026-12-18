use {
    crate::{CaptureError, CaptureGrant, ComponentCapture, Data, SHELL, Workspace},
    std::fs,
};

const LEAF: &str = r#"return component {
    build = function(p) return ui.text((p and p.value) or "empty") end,
}"#;
const DIRECT: &str = r#"local leaf = use "leaf"
return mod { view = function(_, app) return leaf { value = app.left } end }"#;
const DYNAMIC: &str = r#"return mod { view = function(_, app)
    if not app.which then return ui.text "not using it" end
    return use(app.which) { value = app.right }
end }"#;
const LEFT: CaptureGrant<'_> = CaptureGrant {
    owner: "left",
    inputs: &["left"],
};
const RIGHT: CaptureGrant<'_> = CaptureGrant {
    owner: "right",
    inputs: &["which", "right"],
};
const SHELL_GRANT: CaptureGrant<'_> = CaptureGrant {
    owner: SHELL,
    inputs: &[],
};

fn open(shell: &str, mods: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("main.luau", shell);
    for (name, source) in mods {
        write(&format!("mods/{name}/main.luau"), source);
    }
    write("components/leaf.luau", LEAF);
    write(
        "components/outer.luau",
        r#"local leaf = use "leaf"
        return component { build = function(p) return leaf(p) end }"#,
    );
    let ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    assert!(ws.problems().is_empty(), "{:?}", ws.problems());
    (dir, ws)
}

fn pair() -> Workspace {
    let (dir, mut ws) = open(
        r#"return mod { view = function()
            return ui.row { ui.mount "left", ui.mount "right" }
        end }"#,
        &[("left", DIRECT), ("right", DYNAMIC)],
    );
    // Discovery can only consult the loaded libraries and VMs.
    dir.close().unwrap();
    ws.set_host("left", Data::from("one"));
    ws.set_host("right", Data::from("two"));
    ws
}

fn discover<'a>(
    ws: &Workspace,
    picked: CaptureGrant<'_>,
    grants: &[CaptureGrant<'a>],
) -> Result<Vec<(CaptureGrant<'a>, String)>, CaptureError> {
    let revision = ws.component_revision(picked.owner, picked)?;
    ws.component_consumers("leaf", picked.owner, &revision, grants)
}

fn capture<'a>(
    ws: &Workspace,
    (grant, revision): (CaptureGrant<'a>, String),
) -> (ComponentCapture, CaptureGrant<'a>) {
    (
        ws.capture_component(grant.owner, &revision, grant).unwrap(),
        grant,
    )
}

#[test]
fn direct_dynamic_and_transitive_membership_follows_the_cache_without_running_views() {
    let mut ws = pair();
    let grants = [RIGHT, SHELL_GRANT, LEFT];
    let consumers = |ws: &Workspace| {
        let before = ws.views_run();
        let found = discover(ws, LEFT, &grants).unwrap();
        assert_eq!(ws.views_run(), before);
        assert!(!ws.has_outgoing());
        found
            .into_iter()
            .map(|(grant, revision)| {
                assert_eq!(revision, ws.component_revision(grant.owner, grant).unwrap());
                grant.owner
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(consumers(&ws), ["left"]);
    assert_eq!(
        discover(&ws, RIGHT, &grants).err(),
        Some(CaptureError::Denied)
    );
    ws.set_host("which", Data::from("outer"));
    assert_eq!(consumers(&ws), ["left", "right"]);
    let revision = ws.component_revision(RIGHT.owner, RIGHT).unwrap();
    let outer = ws
        .component_consumers("outer", RIGHT.owner, &revision, &grants)
        .unwrap();
    assert_eq!(outer.iter().map(|(g, _)| g.owner).collect::<Vec<_>>(), [
        "right"
    ]);
    ws.clear_host("which", None);
    assert_eq!(consumers(&ws), ["left", "right"]);
}

#[test]
fn no_partial_result_for_missing_duplicated_or_insufficient_grants() {
    let mut ws = pair();
    ws.set_host("which", Data::from("outer"));
    let wrong = CaptureGrant {
        owner: "right",
        inputs: &["which", "left"],
    };
    for grants in [&[][..], &[LEFT], &[RIGHT], &[LEFT, wrong], &[
        LEFT, RIGHT, RIGHT,
    ]] {
        assert_eq!(
            discover(&ws, LEFT, grants).err(),
            Some(CaptureError::Denied)
        );
    }
    let revision = ws.component_revision(LEFT.owner, LEFT).unwrap();
    for name in ["outer", "unknown"] {
        assert_eq!(
            ws.component_consumers(name, LEFT.owner, &revision, &[LEFT, RIGHT])
                .err(),
            Some(CaptureError::Denied)
        );
    }
}

#[test]
fn approval_rescans_membership_and_rejects_a_changed_peer_even_with_an_unchanged_pick() {
    let mut ws = pair();
    let grants = [LEFT, RIGHT];
    let mut first = discover(&ws, LEFT, &grants).unwrap();
    let (left, grant) = capture(&ws, first.pop().unwrap());
    assert!(
        ws.checked_component_path("leaf", LEAF, &[(&left, grant)])
            .is_ok()
    );
    ws.set_host("which", Data::from("outer"));
    assert_eq!(
        ws.checked_component_path("leaf", LEAF, &[(&left, grant)]),
        Err(CaptureError::Denied)
    );
    let found = discover(&ws, LEFT, &grants).unwrap();
    let peer = found.into_iter().find(|(g, _)| g.owner == "right").unwrap();
    let (right, grant) = capture(&ws, peer);
    let both = [(&left, LEFT), (&right, grant)];
    assert!(ws.checked_component_path("leaf", LEAF, &both).is_ok());
    ws.set_host("right", Data::from("newer"));
    assert_eq!(
        ws.component_revision(LEFT.owner, LEFT).unwrap(),
        left.revision()
    );
    assert_eq!(
        ws.checked_component_path("leaf", LEAF, &both),
        Err(CaptureError::Stale)
    );
    assert_eq!(
        ws.capture_component("right", right.revision(), RIGHT).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(
        ws.component_consumers("leaf", "right", right.revision(), &grants)
            .err(),
        Some(CaptureError::Stale)
    );
    let fresh = discover(&ws, LEFT, &grants).unwrap();
    let (newer, grant) = capture(
        &ws,
        fresh.into_iter().find(|(g, _)| g.owner == "right").unwrap(),
    );
    assert!(
        ws.checked_component_path("leaf", LEAF, &[(&left, LEFT), (&newer, grant)])
            .is_ok()
    );
}

#[test]
fn sleeping_instances_still_need_permission_and_a_current_draw() {
    let (_dir, mut ws) = open(
        r#"local leaf = use "leaf"
        return mod {
            init = function() return { shown = true } end,
            update = function(s) s.shown = not s.shown end,
            view = function(s) return ui.hsplit {
                ui.pane { leaf { value = "main" } },
                ui.pane { lazy = true, visible = s.shown, ui.mount { "page", id = "lazy", props = { live = true } } },
            } end,
        }"#,
        &[(
            "page",
            r#"return mod { view = function(_, app, props)
            if props and props.live then return use "leaf" { value = app.feed } end
            return ui.text "base"
        end }"#,
        )],
    );
    let hidden = CaptureGrant {
        owner: "page#lazy",
        inputs: &["feed"],
    };
    let grants = [SHELL_GRANT, hidden];
    ws.send(SHELL, SHELL, Data::Nil);
    assert_eq!(
        discover(&ws, SHELL_GRANT, &[SHELL_GRANT]).err(),
        Some(CaptureError::Denied)
    );
    let owners = discover(&ws, SHELL_GRANT, &grants).unwrap();
    assert!(owners.iter().any(|(grant, _)| grant.owner == hidden.owner));
    ws.set_host("feed", Data::from("newer"));
    let before = ws.views_run();
    assert_eq!(
        discover(&ws, SHELL_GRANT, &grants).err(),
        Some(CaptureError::Stale)
    );
    assert_eq!(ws.views_run(), before);
    ws.send(SHELL, SHELL, Data::Nil);
    assert!(discover(&ws, SHELL_GRANT, &grants).is_ok());
}

#[test]
fn same_named_remount_cannot_inherit_a_picked_revision() {
    let (_dir, mut ws) = open(
        r#"return mod {
            init = function() return { shown = true } end,
            update = function(s) s.shown = not s.shown end,
            view = function(s)
                if not s.shown then return ui.text "empty" end
                return ui.mount { "panel", id = "copy" }
            end,
        }"#,
        &[("panel", DIRECT)],
    );
    let mounted = CaptureGrant {
        owner: "panel#copy",
        ..LEFT
    };
    let base = CaptureGrant {
        owner: "panel",
        ..LEFT
    };
    let grants = [base, mounted];
    let revision = ws.component_revision(mounted.owner, mounted).unwrap();
    assert!(discover(&ws, mounted, &grants).is_ok());
    ws.send(SHELL, SHELL, Data::Nil);
    assert_eq!(
        ws.component_consumers("leaf", mounted.owner, &revision, &grants)
            .err(),
        Some(CaptureError::Denied)
    );
    ws.send(SHELL, SHELL, Data::Nil);
    assert_eq!(
        ws.component_consumers("leaf", mounted.owner, &revision, &grants)
            .err(),
        Some(CaptureError::Stale)
    );
    assert!(discover(&ws, mounted, &grants).is_ok());
}

#[test]
#[ignore = "manual release timings for plans/component-discovery.md"]
fn discovery_cost() {
    use std::{hint::black_box, time::Instant};

    const UNRELATED: &str = r#"return mod { view = function() return ui.text "other" end }"#;
    const REPEATS: usize = 32;
    fn measure<T>(run: impl Fn() -> T) -> u128 {
        let start = Instant::now();
        for _ in 0..REPEATS {
            black_box(run());
        }
        start.elapsed().as_nanos()
    }
    println!("component_discovery,mods,consumers,batch,repeats,known_ns,discover_ns");
    for (total, count) in [(2, 2), (64, 2), (64, 64), (256, 2), (256, 256)] {
        let names: Vec<_> = (0..total).map(|i| format!("pane{i:03}")).collect();
        let mods: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (
                    name.as_str(),
                    if i < count {
                        DIRECT
                    } else {
                        UNRELATED
                    },
                )
            })
            .collect();
        let (_dir, ws) = open(
            r#"return mod { view = function() return ui.text "shell" end }"#,
            &mods,
        );
        let grants: Vec<_> = names[..count]
            .iter()
            .map(|name| CaptureGrant {
                owner: name,
                inputs: &["left"],
            })
            .collect();
        let picked = grants[0];
        let revision = ws.component_revision(picked.owner, picked).unwrap();
        let before = ws.views_run();
        let known = || {
            grants
                .iter()
                .map(|&grant| (grant, ws.component_revision(grant.owner, grant).unwrap()))
                .collect::<Vec<_>>()
        };
        let discover = || {
            ws.component_consumers("leaf", picked.owner, &revision, &grants)
                .unwrap()
        };
        let tokens = |items: Vec<(CaptureGrant<'_>, String)>| {
            items
                .into_iter()
                .map(|(grant, token)| (grant.owner.to_owned(), token))
                .collect::<Vec<_>>()
        };
        assert_eq!(tokens(discover()), tokens(known()));
        for batch in 0..32 {
            let (manual, auto) = if batch % 2 == 0 {
                (measure(known), measure(discover))
            } else {
                let auto = measure(discover);
                (measure(known), auto)
            };
            println!("component_discovery,{total},{count},{batch},{REPEATS},{manual},{auto}");
        }
        assert_eq!(ws.views_run(), before);
        assert!(!ws.has_outgoing());
    }
}

#[test]
fn stateful_consumers_replay_distinct_inputs_and_recheck_every_draw() {
    const COUNTER: &str = r#"local label = use "leaf"
        return component {
            init = function() return { n = 0 } end,
            update = function(state) state.n += 1 end,
            build = function(props, state, app)
                return label { value = props.id .. ":" .. state.n .. app.suffix }
            end,
        }"#;
    let (dir, mut ws) = open(
        r#"return mod { view = function() return ui.text "start" end }"#,
        &[],
    );
    fs::write(dir.path().join("components/counter.luau"), COUNTER).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"local counter = use "counter"
        return mod { view = function()
            return ui.column { counter { id = "left" }, counter { id = "right" } }
        end }"#,
    )
    .unwrap();
    ws.set_host("suffix", Data::from("!"));
    ws.reload();
    let [left, right] = ["shell/counter#left", "shell/counter#right"].map(|owner| CaptureGrant {
        owner,
        inputs: &["suffix"],
    });
    let grants = [SHELL_GRANT, left, right];
    ws.send(left.owner, left.owner, Data::Nil);
    let picked = ws.component_revision(left.owner, left).unwrap();
    let discover = |grants: &[CaptureGrant<'static>]| {
        ws.component_consumers("counter", left.owner, &picked, grants)
    };
    for missing in [&grants[..2], &grants[1..]] {
        assert_eq!(discover(missing).err(), Some(CaptureError::Denied));
    }
    let draws: Vec<_> = discover(&grants)
        .unwrap()
        .into_iter()
        .map(|pair| capture(&ws, pair))
        .collect();
    let evidence: Vec<_> = draws.iter().map(|(draw, grant)| (draw, *grant)).collect();
    // No preview may reopen this file or its helper from disk.
    dir.close().unwrap();
    let after = COUNTER.replace("props.id ..", r#""new " .. props.id .."#);
    let runs = ws.views_run();
    let prepare =
        |candidate: &str| ws.prepare_component_change("counter", COUNTER, candidate, &evidence);
    let job = prepare(&after).unwrap();
    let invalid = prepare("invalid !").unwrap();
    let worker = std::thread::spawn(move || {
        assert_eq!(invalid.run().err(), Some(CaptureError::Replay));
        job.run().unwrap()
    });
    let views = ws
        .preview_component_change("counter", COUNTER, &after, &evidence)
        .unwrap();
    let replayed = worker.join().unwrap();
    assert_eq!(replayed.len(), evidence.len());
    for (((draw, _), (old, new)), view) in evidence.iter().zip(&replayed).zip(&views) {
        assert_eq!(Some(old), ws.slot(draw.owner()).unwrap().view());
        assert_eq!(new, view);
    }
    for ((draw, grant), view) in evidence.iter().zip(&views) {
        if grant.owner == SHELL {
            assert_eq!(Some(view), ws.slot(SHELL).unwrap().view());
            continue;
        }
        let expected = if grant.owner == left.owner {
            "new left:1!"
        } else {
            "new right:0!"
        };
        assert!(matches!(view, crate::Node::Text(text) if text.text == expected));
        assert_eq!(
            draw.preview_edit(&ws, *grant, COUNTER, &after).err(),
            Some(CaptureError::Unsupported)
        );
        assert!(draw.replay().unwrap().matches);
    }
    assert_eq!(ws.views_run(), runs);
    assert!(!ws.has_outgoing());
    for bad in [
        COUNTER.replace("init = function() return { n = 0 } end,", ""),
        COUNTER.replace(
            "update = function",
            r#"subscribe = { "extra" }, update = function"#,
        ),
        COUNTER.replace("return label", "state.n += 1; return label"),
        COUNTER.replace("return label", "props.id = 'changed'; return label"),
        COUNTER.replace("return label", "local hidden = app.secret; return label"),
    ] {
        assert_eq!(
            ws.preview_component_change("counter", COUNTER, &bad, &evidence)
                .err(),
            Some(CaptureError::Unsupported)
        );
    }
    assert_eq!(
        ws.preview_component_change("counter", COUNTER, "invalid !", &evidence)
            .err(),
        Some(CaptureError::Replay)
    );
    assert!(
        ws.checked_component_path("counter", COUNTER, &evidence)
            .is_ok()
    );
    ws.send(right.owner, right.owner, Data::Nil);
    assert_eq!(ws.component_revision(left.owner, left).unwrap(), picked);
    assert_eq!(
        ws.checked_component_path("counter", COUNTER, &evidence),
        Err(CaptureError::Stale)
    );
}

#[test]
fn replay_outlives_workspace_and_cannot_approve_new_consumers() {
    let job = {
        let mut ws = pair();
        let consumers = discover(&ws, LEFT, &[LEFT, RIGHT]).unwrap();
        let captures: Vec<_> = consumers
            .into_iter()
            .map(|pair| capture(&ws, pair))
            .collect();
        let evidence: Vec<_> = captures
            .iter()
            .map(|(draw, grant)| (draw, *grant))
            .collect();
        let after = LEAF.replace("ui.text(", r#"ui.text("new " .. "#);
        let job = ws
            .prepare_component_change("leaf", LEAF, &after, &evidence)
            .unwrap();
        for (draw, _) in &evidence {
            assert_eq!(std::sync::Arc::strong_count(&draw.expected), 2);
        }
        ws.set_host("which", Data::from("leaf"));
        assert_eq!(
            ws.checked_component_path("leaf", LEAF, &evidence),
            Err(CaptureError::Denied)
        );
        job
    };
    let result = std::thread::spawn(move || job.run())
        .join()
        .unwrap()
        .unwrap();
    assert!(result.iter().any(|(old, new)| {
        matches!((old,new),(crate::Node::Text(a),crate::Node::Text(b))
            if a.text=="one" && b.text=="new one")
    }));
}

#[test]
fn worker_rejects_a_baseline_that_depends_on_a_live_closure() {
    let (_dir, mut ws) = open(
        r#"local leaf=use "leaf"
        local hidden = "before"
        return mod {
            update = function() hidden = "after" end,
            view = function() return leaf { value = hidden } end,
        }"#,
        &[],
    );
    ws.send(SHELL, SHELL, Data::Nil);
    let rev = ws.component_revision(SHELL, SHELL_GRANT).unwrap();
    let draw = ws.capture_component(SHELL, &rev, SHELL_GRANT).unwrap();
    let job = ws
        .prepare_component_change("leaf", LEAF, &format!("{LEAF}\n"), &[(&draw, SHELL_GRANT)])
        .unwrap();
    let result = std::thread::spawn(move || job.run()).join().unwrap();
    assert_eq!(result.err(), Some(CaptureError::Replay));
}
