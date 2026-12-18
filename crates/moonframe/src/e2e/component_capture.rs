//! Capture the selected row through a read of the running GPUI app.
#[path = "../../../moonframe-core/fixtures/component_capture.rs"]
mod shared;

use {
    crate::e2e::{Natives, Registry, Root, TestAppContext, folder, open_with_root, px},
    gpui_kit::{AppContext as _, Modifiers, point},
    moonframe_core::Workspace,
    shared::{SHELL, install, measure, observe},
    std::time::Instant,
};

#[gpui_kit::test]
fn capture_selected_file(cx: &mut TestAppContext) {
    let dir = folder(SHELL);
    let files = install(dir.path());
    let mut ws = Workspace::open(dir.path(), false);
    ws.set_host("files", files);
    let mut window = open_with_root(
        cx,
        ws,
        dir,
        Registry::default(),
        Natives::default(),
        Root::new,
    );
    window.settle();
    let app = window.app.clone();
    let old = window
        .cx
        .read_entity(&app, |app, _| observe(&app.workspace, false));
    window.click("tree-row");
    window
        .cx
        .simulate_mouse_move(point(px(0.), px(0.)), None, Modifiers::none());
    window.settle();
    let row = window.bounds("tree-row");
    assert!(row.size.width > px(0.) && row.size.height > px(0.));
    let selected = window.cx.read_entity(&app, |app, _| {
        let live = observe(&app.workspace, true);
        live.verify(&app.workspace, &old);
        live
    });
    measure("gpui", || {
        let start = Instant::now();
        window.cx.run_until_parked();
        let idle = start.elapsed().as_nanos();
        let (capture, replay) = window
            .cx
            .read_entity(&app, |app, _| selected.sample(&app.workspace));
        (idle, capture, replay)
    });
    window.settle();
    assert_eq!(row, window.bounds("tree-row"));
    window.cx.read_entity(&app, |app, _| {
        assert_eq!(selected, observe(&app.workspace, true))
    });
    eprintln!("GPUI selected row {row:?}");
    let check = app.update(window.cx, |app, cx| {
        let check = shared::arm(&mut app.workspace);
        app.toggle_inspect(cx);
        check
    });
    window.settle();
    window.click("tree-row");
    window.cx.read_entity(&app, |app, _| check(&app.workspace));
}
