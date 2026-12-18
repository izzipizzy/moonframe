#![allow(clippy::unwrap_used)]

use {
    crate::window_agent::proposal::module::{ComponentReview, LocalReview},
    moonframe_core::{CaptureError, CaptureGrant, Node, SHELL, Workspace},
    std::{fs, thread},
};

const SOURCE: &str = r#"return component {
    init = function() return {n = 0} end,
    update = function(state) state.n += 1 end,
    build = function(_, state) return ui.text { "Count " .. state.n } end,
}"#;
const CHILD: &str = "shell/counter#main";

#[test]
fn only_the_matching_replay_can_approve_and_every_input_is_rechecked() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("components/counter.luau");
    fs::create_dir(root.path().join("components")).unwrap();
    fs::write(&path, SOURCE).unwrap();
    fs::write(
        root.path().join("main.luau"),
        r#"local counter = use "counter"
        return mod { view = function() return counter { id = "main" } end }"#,
    )
    .unwrap();
    let mut ws = Workspace::open_for_window(root.path(), false, None, Default::default());
    let draws = [SHELL, CHILD].map(|owner| {
        let grant = CaptureGrant { owner, inputs: &[] };
        let revision = ws.component_revision(owner, grant).unwrap();
        (
            ws.capture_component(owner, &revision, grant).unwrap(),
            grant,
        )
    });
    let evidence = draws.each_ref().map(|(draw, grant)| (draw, *grant));
    let candidate = SOURCE.replace("Count ", "Items ");
    let review = || ComponentReview::new("counter", SOURCE, &candidate).unwrap();
    let prepare = || review().prepare(&ws, &evidence).unwrap();
    assert!(matches!(
        review().prepare(&ws, &evidence[..1]),
        Err(CaptureError::Denied)
    ));
    let (pending, _) = prepare();
    let (_, other) = prepare();
    assert!(matches!(
        pending.finish(other.run().unwrap()),
        Err(CaptureError::Stale)
    ));

    let (_, rejected) = prepare();
    assert!(matches!(
        rejected.run_checked(|_, _, _| Err(CaptureError::Unsupported)),
        Err(CaptureError::Unsupported)
    ));

    let owned = draws.each_ref().map(|(_, grant)| {
        let revision = ws.component_revision(grant.owner, *grant).unwrap();
        (
            ws.capture_component(grant.owner, &revision, *grant)
                .unwrap(),
            *grant,
        )
    });
    let (local, job) = LocalReview::prepare(
        &ws,
        "counter",
        SOURCE.into(),
        candidate.clone(),
        Vec::from(owned),
    )
    .unwrap();
    let checked = thread::spawn(move || job.run()).join().unwrap().unwrap();
    assert!(checked.views.is_empty());
    let patch = local
        .finish(&ws, checked)
        .unwrap()
        .approve(&ws, SOURCE)
        .unwrap();
    assert_eq!(patch.apply_to(SOURCE).unwrap(), candidate);
    let (pending, job) = prepare();
    let checked = thread::spawn(move || job.run()).join().unwrap().unwrap();
    let preview = pending.finish(checked).unwrap();
    let synchronous = review().preview(&ws, &evidence).unwrap();
    for owner in [SHELL, CHILD] {
        assert_eq!(preview.view(owner), synchronous.view(owner));
    }
    assert!(matches!(preview.view(CHILD),Some(Node::Text(t)) if t.text=="Items 0"));
    let patch = preview.approve(&ws, SOURCE).unwrap();
    assert_eq!(patch.apply_to(SOURCE).unwrap(), candidate);
    fs::write(&path, "external change").unwrap();
    assert!(matches!(
        synchronous.approve(&ws, &fs::read_to_string(&path).unwrap()),
        Err(CaptureError::Stale)
    ));

    fs::write(&path, SOURCE).unwrap();
    let (pending, job) = prepare();
    ws.send(SHELL, CHILD, "increment".into());
    let checked = thread::spawn(move || job.run()).join().unwrap().unwrap();
    let stale = pending.finish(checked).unwrap();
    assert!(matches!(
        stale.approve(&ws, SOURCE),
        Err(CaptureError::Stale)
    ));
    assert_eq!(fs::read_to_string(path).unwrap(), SOURCE);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod relay;

#[test]
fn inert_review_rejects_unsupported_descendants_and_oversize_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let before = r#"return component { build=function() return ui.text "before" end }"#;
    fs::create_dir(dir.path().join("components")).unwrap();
    fs::write(dir.path().join("components/sample.luau"), before).unwrap();
    fs::write(
        dir.path().join("main.luau"),
        r#"local sample=use "sample"
        return mod { view=function() return ui.row {sample {}} end }"#,
    )
    .unwrap();
    let ws = Workspace::open_for_window(dir.path(), false, None, Default::default());
    let grant = CaptureGrant {
        owner: SHELL,
        inputs: &[],
    };
    let prepare = |body: &str| {
        let revision = ws.component_revision(SHELL, grant).unwrap();
        let draw = ws.capture_component(SHELL, &revision, grant).unwrap();
        let after = format!("return component {{ build=function() {body} end }}");
        LocalReview::prepare(&ws, "sample", before.into(), after, vec![(draw, grant)]).unwrap()
    };
    for (body, expected) in [
        (
            r#"return ui.row { ui.input {secret=true,value="hidden"} }"#,
            CaptureError::Unsupported,
        ),
        (
            r#"return ui.row { ui.image {src="untrusted.png"} }"#,
            CaptureError::Unsupported,
        ),
        (
            r#"return ui.row { ui.mount "peer" }"#,
            CaptureError::Unsupported,
        ),
        (
            r#"local rows={} for i=1,2050 do rows[i]=ui.spacer() end return ui.column(rows)"#,
            CaptureError::Limit,
        ),
    ] {
        let (_, job) = prepare(body);
        let error = thread::spawn(move || {
            let mut validated = false;
            let result = job.run_inert(|_, _, _| {
                validated = true;
                Ok(())
            });
            assert!(validated, "rejection must be in projection, after replay");
            result.err()
        })
        .join()
        .unwrap();
        assert_eq!(error, Some(expected), "{body}");
    }

    let controls = r#"return ui.column {
        scroll=true, keys={enter="go"}, wheel="zoom", measure="size", copy="secret", context="menu",
        ui.button {"Save", msg="save", semantic={action="save",id="hidden"}},
        ui.input {focus=true, id="field", change="change", value="sample"},
        ui.text {"Caption", copy="secret", context="menu"},
    }"#;
    let (review, job) = prepare(controls);
    let other = prepare(controls).1;
    let checked = thread::spawn(move || other.run_inert(|_, _, _| Ok(())))
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(review.finish(&ws, checked).err(), Some(CaptureError::Stale));
    let error = thread::spawn(move || job.run_inert(|_, _, _| Err(CaptureError::Denied)))
        .join()
        .unwrap()
        .err();
    assert_eq!(error, Some(CaptureError::Denied));
    let (review, job) = prepare(controls);
    let checked = thread::spawn(move || {
        job.run_inert(|_, _, node| {
            let Node::Stack(root) = node else {
                panic!()
            };
            let Node::Stack(original) = &root.children[0] else {
                panic!()
            };
            assert!(original.measure.is_some() && original.pointer.is_some());
            assert!(original.extras.copy.is_some() && original.extras.context.is_some());
            assert!(original.children[0].semantic_action().is_some());
            Ok(())
        })
    })
    .join()
    .unwrap()
    .unwrap();
    let preview = review.finish(&ws, checked).unwrap();
    let Node::Stack(root) = preview.inert_view(0).unwrap() else {
        panic!()
    };
    let Node::Stack(projected) = &root.children[0] else {
        panic!()
    };
    assert_eq!(projected.keys, Default::default());
    assert!(projected.measure.is_none() && projected.pointer.is_none());
    assert_eq!(projected.extras, Default::default());
    assert!(matches!(&projected.children[0], Node::Button(b)
            if b.disabled && b.action.is_none() && b.extras == Default::default()));
    assert!(matches!(&projected.children[1], Node::Text(t) if t.text == "sample"));
    assert!(matches!(&projected.children[2], Node::Text(t) if t.extras == Default::default()));
    assert_eq!(
        preview.approve(&ws, "competing edit").err(),
        Some(CaptureError::Stale)
    );
}
