// keep-sorted start
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod cost;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
#[path = "../../../moonframe/src/e2e/palette_review.rs"]
mod driver;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod journey;
mod pick;
#[cfg(all(not(feature = "sealed"), any(target_os = "macos", target_os = "linux")))]
mod review;
#[path = "../../../moonframe-core/fixtures/command_palette.rs"]
mod shared;
// keep-sorted end

use {
    crate::{
        Ui,
        tests::{folder, open, settle, shows},
    },
    rune::{Key, KeyEvent, Mods, Runtime},
};

fn press(window: &mut Runtime<Ui>, key: Key) {
    window.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(window);
}

#[test]
fn return_respects_availability_and_delivers_once() {
    let dir = folder(shared::SHELL);
    let mut window = open(dir.path());
    window.on_key = Some(crate::on_key);
    window.poll = Some(crate::poll);
    shared::check_open(&window.state.workspace());
    press(&mut window, Key::Enter);
    assert!(shows(&window, "Reload"));
    assert!(shows(&window, "log:"));
    shared::check_open(&window.state.workspace());
    press(&mut window, Key::Down);
    press(&mut window, Key::Enter);
    shared::check_closed(&window.state.workspace());
    assert!(shows(&window, "log:|theme"));
    assert!(!shows(&window, "Theme"));
}

#[test]
fn filtering_expires_the_agent_target() {
    let dir = folder(shared::SHELL);
    let mut window = open(dir.path());
    window.on_key = Some(crate::on_key);
    window.poll = Some(crate::poll);
    let previous = shared::check_open(&window.state.workspace());
    press(&mut window, Key::Text("t".into()));
    window.update(|ui, _| shared::dispatch_filtered(&mut ui.workspace_mut(), &previous));
    settle(&mut window);
    shared::check_closed(&window.state.workspace());
    assert!(shows(&window, "log:|theme"));
    assert!(!shows(&window, "Theme"));
}
