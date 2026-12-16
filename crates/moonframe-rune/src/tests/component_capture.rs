//! Capture the selected row in the running Rune runtime.
#[path = "../../../moonframe-core/fixtures/component_capture.rs"]
mod shared;

use {
    crate::{
        poll,
        tests::{click_at, folder, open, rect_of, settle},
    },
    shared::{SHELL, install, measure, observe},
    std::time::Instant,
};

#[test]
fn capture_selected_file() {
    let dir = folder(SHELL);
    let files = install(dir.path());
    let mut window = open(dir.path());
    window.poll = Some(poll);
    window.update(|ui, _| {
        ui.workspace_mut().set_host("files", files);
    });
    settle(&mut window);
    let old = observe(&window.state.workspace(), false);
    let file = |el: &rune::ElementInfo| el.label.as_deref() == Some("readme.md");
    let target = rect_of(&window, file);
    click_at(&mut window, target);
    // Let hover work finish before measuring idle housekeeping.
    window.pointer_leave();
    settle(&mut window);
    let row = rect_of(&window, file);
    assert!(row[2] > 0. && row[3] > 0.);
    let selected = observe(&window.state.workspace(), true);
    assert_eq!(window.wake_deadline(), None);
    selected.verify(&window.state.workspace(), &old);
    measure("rune", || {
        let start = Instant::now();
        let changed = window.update_if(|ui, tx| poll(ui, 0., tx));
        let idle = start.elapsed().as_nanos();
        assert!(!changed);
        let (capture, replay) = selected.sample(&window.state.workspace());
        (idle, capture, replay)
    });
    settle(&mut window);
    assert_eq!(window.wake_deadline(), None);
    assert_eq!(row, rect_of(&window, file));
    assert_eq!(selected, observe(&window.state.workspace(), true));
    eprintln!("Rune selected row {row:?}");
    let check = shared::arm(&mut window.state.workspace_mut());
    window.update(|ui, _| ui.inspect_for(moonframe_core::SHELL));
    settle(&mut window);
    click_at(&mut window, row);
    check(&window.state.workspace());
}
