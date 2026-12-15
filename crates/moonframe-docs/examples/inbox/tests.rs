use {
    crate::{LIMIT, ROOT, Result, capture, read, replay, run, sources::Sources},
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
    let run = run(Path::new(ROOT), &input, Some(&saved["sources"]), false)?;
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
    let observed = run(root.path(), &saved["input"], Some(&saved["sources"]), false)?;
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
