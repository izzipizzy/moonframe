// keep-sorted start
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod cost;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
#[path = "palette_review.rs"]
mod driver;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod journey;
mod pick;
#[cfg(all(feature = "studio", any(target_os = "macos", target_os = "linux")))]
mod review;
#[path = "../../../moonframe-core/fixtures/command_palette.rs"]
mod shared;
// keep-sorted end

use {
    crate::e2e::{TestAppContext, Window, open},
    gpui_kit::AppContext as _,
    std::time::{Duration, Instant},
};

fn check_open(window: &mut Window<'_>) -> String {
    assert!(window.shows("command-palette-row"));
    assert_eq!(window.log(), "");
    window
        .cx
        .read_entity(&window.app, |app, _| shared::check_open(&app.workspace))
}

fn check_closed(window: &mut Window<'_>) {
    // Closed commands lose authority immediately. GPUI still paints the
    // outgoing overlay until the stylesheet's slide-fade has finished.
    window
        .cx
        .read_entity(&window.app, |app, _| shared::check_closed(&app.workspace));
    let deadline = Instant::now() + Duration::from_secs(1);
    while window.shows("command-palette-row") {
        assert!(Instant::now() < deadline, "palette did not finish closing");
        std::thread::sleep(Duration::from_millis(16));
        window.settle();
    }
    assert_eq!(window.log(), "|theme");
}

#[gpui_kit::test]
fn return_respects_availability_and_delivers_once(cx: &mut TestAppContext) {
    let mut window = open(cx, shared::SHELL);
    check_open(&mut window);
    window.keys("enter");
    check_open(&mut window);
    window.keys("down");
    window.keys("enter");
    check_closed(&mut window);
}

#[gpui_kit::test]
fn filtering_expires_the_agent_target(cx: &mut TestAppContext) {
    let mut window = open(cx, shared::SHELL);
    let previous = check_open(&mut window);
    window.typed("t");
    window.cx.update(|_, cx| {
        window.app.update(cx, |app, cx| {
            shared::dispatch_filtered(&mut app.workspace, &previous);
            cx.notify();
        });
    });
    window.settle();
    check_closed(&mut window);
}
