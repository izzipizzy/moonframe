//! Cairn keeps a palette open during a live edit, but starts each session closed.
use {
    crate::{AppLayer, Data, Persist, Roots, SHELL, Workspace, tests::Memory},
    std::path::Path,
};

#[test]
fn palette_visibility_distinguishes_a_live_edit_from_a_restored_session() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let memory = Memory::default();
    let launch = || {
        let roots = Roots::bundled(
            root.join("app"),
            vec![root.join("examples/projects")],
            AppLayer {
                path: root.join("examples/cairn"),
                keep: vec![],
            },
        );
        Workspace::open_for_window(
            roots,
            false,
            Some(Box::new(memory.clone())),
            Default::default(),
        )
    };
    let assert_open = |ws: &Workspace, expected| {
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let state = ws.slot("palette").unwrap().state().unwrap().unwrap();
        assert_eq!(state.get("open"), Some(&Data::Bool(expected)));
    };
    let mut ws = launch();
    assert_open(&ws, false);
    ws.send(SHELL, "palette", "open".into());
    assert_open(&ws, true);
    ws.reload();
    assert_open(&ws, true);
    ws.send(SHELL, "palette", "close".into());
    ws.reload();
    assert_open(&ws, false);
    ws.send(SHELL, "palette", "open".into());
    ws.flush();
    drop(ws);
    assert_eq!(
        memory.state("mod:palette").unwrap().get("open"),
        Some(&Data::Bool(true))
    );
    assert_open(&launch(), false);
}
