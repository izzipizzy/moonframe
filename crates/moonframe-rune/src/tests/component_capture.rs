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

const INSPECT_LAYOUT: &str = include_str!("../../../moonframe-core/fixtures/inspect-layout.luau");

#[test]
fn layout_only_click_returns_the_public_row_without_dispatch_or_capture() {
    use moonframe_core::{CaptureGrant, CapturePicker, SHELL};
    let dir = folder(INSPECT_LAYOUT);
    let mut window = open(dir.path());
    window.poll = Some(poll);
    window.state.workspace_mut().arm_capture(
        CapturePicker::new(
            CaptureGrant {
                owner: SHELL,
                inputs: &[],
            },
            |_| panic!("layout inspection consumed a capture grant"),
        )
        .with_action(),
    );
    for (label, result) in [
        ("descendant", "studio.select/second"),
        ("private", "miss"),
        ("duplicate", "miss"),
    ] {
        let arm = rect_of(&window, |el| el.text.as_deref() == Some("arm"));
        click_at(&mut window, arm);
        assert!(crate::tests::shows(&window, "log:armed/0/0"));
        let row = rect_of(&window, |el| el.text.as_deref() == Some(label));
        click_at(&mut window, row);
        assert!(
            crate::tests::shows(&window, &format!("log:{result}/0/0")),
            "{label}"
        );
        assert!(
            window
                .state
                .workspace()
                .capture_pick_revision(SHELL)
                .is_some()
        );
    }
}

#[test]
fn layout_only_rejects_a_redraw_between_release_and_resolution() {
    use moonframe_core::{Data, SHELL};
    let dir = folder(INSPECT_LAYOUT);
    let mut window = open(dir.path());
    window.poll = Some(poll);
    let arm = rect_of(&window, |el| el.text.as_deref() == Some("arm"));
    click_at(&mut window, arm);
    let [x, y, w, h] = rect_of(&window, |el| el.text.as_deref() == Some("descendant"));
    let (x, y) = (x + w / 2., y + h / 2.);
    window.pointer_down(x, y);
    window.pointer_up(x, y);
    window.update(|ui, _| {
        ui.workspace_mut().send(SHELL, SHELL, Data::from("redraw"));
    });
    settle(&mut window);
    assert!(crate::tests::shows(&window, "log:miss/0/1"));
}
