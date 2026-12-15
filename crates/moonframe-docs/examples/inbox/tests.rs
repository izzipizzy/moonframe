use {
    crate::{
        LIMIT, OWNERS, ROOT, Result, capture, drain, feed::Feed, pane::Pane, read, replay, run,
        sources::Sources, stages::Stages,
    },
    moonframe_core::{Data, ListWindow, Node, Workspace},
    serde_json::{Value, json},
    std::path::Path,
};

fn fixture() -> Result<Value> {
    read(&include_bytes!("../../../../scripts/explorer/raw/two-inbox.json")[..])
}

#[test]
fn full_capture_matches_checked_in_isolated_replay() -> Result<()> {
    let saved = fixture()?;
    assert_eq!(capture()?, saved);
    replay(&saved, false)?;
    assert_eq!(saved["during"]["left"], saved["before"]["left"]);
    assert_eq!(saved["during"]["right"], saved["after"]["right"]);
    assert_eq!(saved["after"]["left"]["draws"], json!([1, 3]));
    assert_eq!(saved["after"]["right"]["draws"], json!([1, 2]));
    assert_eq!(saved["after"]["right"]["focus"], "thread/50004");
    assert_eq!(saved["activated"][1]["message"]["open"], "thread/50004");
    assert_eq!(saved["effects"][0]["message"]["open"], "thread/50004");
    Ok(())
}

#[test]
fn different_prepend_and_scroll_inputs_drive_the_replay() -> Result<()> {
    let saved = fixture()?;
    let input = json!({"first":[100,103],"prepend":[4,12,7]});
    let run = run(
        Path::new(ROOT),
        &input,
        Some(&saved["sources"]),
        false,
        &mut Stages::default(),
    )?;
    assert_eq!(run.record["after"]["left"]["shown"], json!([107, 114]));
    assert_eq!(run.record["after"]["right"]["shown"], json!([115, 122]));
    replay(&run.record, false)?;
    Ok(())
}

#[test]
fn replay_accepts_a_crlf_checkout_of_the_recorded_sources() -> Result<()> {
    let saved = fixture()?;
    let components = saved["sources"]["components"]
        .as_object()
        .ok_or("missing components")?;
    let root = tempfile::tempdir()?;
    for name in components.keys() {
        let file = format!("{name}.luau");
        let text = std::fs::read_to_string(Path::new(ROOT).join(&file))?;
        std::fs::write(
            root.path().join(file),
            text.replace("\r\n", "\n").replace('\n', "\r\n"),
        )?;
    }
    let observed = run(
        root.path(),
        &saved["input"],
        Some(&saved["sources"]),
        false,
        &mut Stages::default(),
    )?;
    assert_eq!(observed.record, saved);
    Ok(())
}

#[test]
fn rejects_drift_missing_dependencies_and_non_component_paths() -> Result<()> {
    let saved = fixture()?;
    let empty = tempfile::tempdir()?;
    assert!(Sources::prepare(empty.path(), Some(&saved["sources"]), false).is_err());
    let mut missing = saved.clone();
    missing["sources"]["components"]
        .as_object_mut()
        .ok_or("no sources")?
        .remove("avatar");
    assert!(replay(&missing, false).is_err());
    for path in ["/sources/components/avatar", "/sources/mounts/right"] {
        let mut changed = saved.clone();
        *changed.pointer_mut(path).ok_or("missing digest")? = json!("changed");
        assert!(replay(&changed, false).is_err());
    }
    let mut invalid = saved;
    invalid["sources"]["components"]["../main"] = json!("bad");
    assert!(replay(&invalid, false).is_err());
    Ok(())
}

#[test]
fn rejects_divergent_observations_and_effects() -> Result<()> {
    for path in [
        "/during/rejected/left",
        "/after/right/focus",
        "/before/left/anchor",
        "/after/left/selected",
        "/during/right/shown",
        "/after/right/list/built",
        "/during/pending",
        "/effects/0/sender",
        "/activated/1/message/open",
    ] {
        let mut changed = fixture()?;
        *changed.pointer_mut(path).ok_or("missing observation")? = Value::Null;
        assert!(replay(&changed, false).is_err(), "{path}");
    }
    Ok(())
}

#[test]
fn bounds_bytes_before_parsing_and_rejects_out_of_range_recipes() -> Result<()> {
    let mut padded = serde_json::to_vec(&fixture()?)?;
    padded.resize(LIMIT + 10, b' ');
    let mut reader = padded.as_slice();
    assert!(read(&mut reader).is_err());
    assert_eq!(reader.len(), 9);
    let mut invalid = fixture()?;
    invalid["input"]["prepend"][2] = json!(u64::MAX);
    assert!(replay(&invalid, false).is_err());
    Ok(())
}

#[test]
fn stages_account_for_both_winners_and_shared_work() -> Result<()> {
    let stages = Stages::sample(&fixture()?, false)?;
    let header = stages.header();
    let values = stages.values();
    let numbers = values
        .split(',')
        .map(str::parse::<u128>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let fields = header
        .split(',')
        .zip(numbers)
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(fields.len(), header.split(',').count());
    assert_eq!(fields.len(), values.split(',').count());
    let mut total = 0;
    for (owner, request, reads) in [("left", 3, 65), ("right", 2, 66)] {
        let field = |key: &str| fields[format!("{owner}_{key}").as_str()];
        assert_eq!(field("request"), request);
        assert_eq!(field("reads"), reads);
        assert_eq!(field("draws"), 1);
        assert!(field("view_ns") <= field("install_ns"));
        assert!(field("rows_ns") <= field("restore_ns"));
        let apply = field("install_ns") + field("restore_ns");
        assert_eq!(
            field("view_ns") + field("rows_ns") + field("other_ns"),
            apply
        );
        total += apply;
    }
    assert_eq!(fields["apply_pair_ns"], total);
    let sequential = fields
        .iter()
        .filter(|(key, _)| {
            key.ends_with("_ns")
                && ![
                    "view_ns",
                    "rows_ns",
                    "other_ns",
                    "apply_pair_ns",
                    "replay_ns",
                ]
                .iter()
                .any(|suffix| key.ends_with(suffix))
        })
        .map(|(_, value)| value)
        .sum::<u128>();
    assert_eq!(fields["replay_ns"], sequential);
    for owner in ["left", "right", "stale"] {
        for key in ["schedule_ns", "publish_ns", "notify_ns"] {
            assert!(fields.contains_key(format!("{owner}_{key}").as_str()));
        }
    }
    Ok(())
}

#[test]
fn stages_require_the_same_anchors_and_counters() -> Result<()> {
    for path in [
        "/after/left/anchor",
        "/after/right/draws",
        "/winner_reads/left",
    ] {
        let mut changed = fixture()?;
        *changed.pointer_mut(path).ok_or("missing observation")? = Value::Null;
        assert!(Stages::sample(&changed, false).is_err(), "{path}");
    }
    Ok(())
}

fn start_inboxes(ws: &mut Workspace) -> Result<Pane> {
    fn start(ws: &mut Workspace, owner: &'static str) -> Result<Pane> {
        let feed = Feed::start(owner, false)?;
        let wake = feed.wake(1, &mut Stages::default())?;
        Pane::start(ws, owner, wake, 0, 0.0)
    }
    let left = start(ws, "left")?;
    start(ws, "right")?;
    drain(ws, ["thread/4", "thread/4"])?;
    Ok(left)
}

fn compare_inboxes(ws: &Workspace, fresh: &Workspace) -> Result<()> {
    for app in [ws, fresh] {
        assert!(app.problems().is_empty(), "{:?}", app.problems());
    }
    for owner in OWNERS {
        let actual = ws.slot(owner).ok_or("missing inbox")?;
        let expected = fresh.slot(owner).ok_or("missing reference")?;
        assert_eq!(
            actual.state().ok_or("no state")??,
            expected.state().ok_or("no reference state")??
        );
        if actual.view().ok_or("no view")? != expected.view().ok_or("no reference view")? {
            return Err(format!("{owner} diverged from full construction").into());
        }
    }
    Ok(())
}

fn first_row(ws: &Workspace) -> Result<&Node> {
    ws.list("left", "threads")
        .and_then(|list| list.rows.first())
        .ok_or_else(|| "missing first conversation".into())
}

#[test]
fn incremental_inbox_scroll_changes_actions_without_a_view_or_revision() -> Result<()> {
    let saved = fixture()?;
    let prepare = || Sources::prepare(Path::new(ROOT), Some(&saved["sources"]), false);
    let unmodified = prepare()?;
    let mut fresh = unmodified.open();
    let sources = prepare()?;
    sources.enable_row_reuse()?;
    let mut ws = sources.open();
    let pane = start_inboxes(&mut ws)?;
    let reference = start_inboxes(&mut fresh)?;
    compare_inboxes(&ws, &fresh)?;

    // A cursor update runs the owner, transferring the unchanged first row.
    let children = |app: &Workspace| -> Result<*const Node> {
        let Node::Stack(row) = first_row(app)? else {
            return Err("expected conversation stack".into());
        };
        Ok(row.children.as_ptr())
    };
    let original = children(&ws)?;
    let prior = ws.views_run();
    let focus = Data::map([("focus", "thread/6".into())]);
    for app in [&mut ws, &mut fresh] {
        app.send("left", "left", focus.clone());
    }
    assert_eq!(ws.views_run(), prior + 1);
    assert_eq!(children(&ws)?, original);
    compare_inboxes(&ws, &fresh)?;

    let revision = ws.host_revision("left").ok_or("missing revision")?;
    let views = ws.views_run();
    for start in [1, ListWindow::FIRST.len * 2, 0] {
        let window = ListWindow {
            start,
            ..ListWindow::FIRST
        };
        assert!(ws.set_list_window("left", "threads", window));
        assert!(!ws.set_list_window("left", "threads", window));
        assert_eq!(ws.host_revision("left"), Some(revision));
        assert_eq!(ws.views_run(), views);
        let first = first_row(&ws)?
            .semantic_action()
            .ok_or("no thread action")?;
        assert_eq!(first.id, format!("thread/{start}"));

        // Force a full build at this position, bypassing the scoped splice.
        fresh.set_list_window("left", "threads", window);
        let prior = fresh.views_run();
        fresh.send("left", "left", focus.clone());
        assert_eq!(fresh.views_run(), prior + 1);
        compare_inboxes(&ws, &fresh)?;
        if start > 6 {
            // The right pane still owns the same id. It cannot satisfy a left click.
            assert!(pane.activate_focus(&mut ws).is_err());
            assert!(reference.activate_focus(&mut fresh).is_err());
            assert_eq!(ws.views_run(), views);
        }
    }
    pane.activate_focus(&mut ws)?;
    reference.activate_focus(&mut fresh)?;
    compare_inboxes(&ws, &fresh)?;
    for app in [&mut ws, &mut fresh] {
        for (owner, id) in [("left", "thread/6"), ("right", "thread/4")] {
            let list = app.list(owner, "threads").ok_or("missing threads")?;
            let selected: Vec<_> = list
                .rows
                .iter()
                .filter(|row| matches!(row, Node::Stack(stack) if stack.selected))
                .filter_map(Node::semantic_action)
                .map(|action| action.id.as_str())
                .collect();
            assert_eq!(selected, [id]);
        }
        assert_eq!(app.take_outbox(), vec![(
            "left".to_owned(),
            "left".to_owned(),
            Data::map([("open", "thread/6".into())])
        )]);
    }
    Ok(())
}
