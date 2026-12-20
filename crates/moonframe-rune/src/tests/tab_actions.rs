//! Route actual pointer and shortcut events through the Rune runtime.
#[path = "../../../moonframe-core/fixtures/tab_actions.rs"]
mod shared;

use {
    crate::{
        Ui,
        tests::{click_at, folder, open, rect_of, settle, shows},
    },
    rune::{Key, KeyEvent, Mods, Runtime},
    shared::{DEMO, INITIAL, ROTATED, check},
};

fn demo() -> (tempfile::TempDir, Runtime<Ui>) {
    let dir = folder(DEMO);
    let mut window = open(dir.path());
    window.poll = Some(crate::poll);
    window.on_key = Some(crate::on_key);
    window.state.workspace_mut().trace_view("shell", true);
    (dir, window)
}

fn press(window: &mut Runtime<Ui>) {
    window.key(KeyEvent {
        key: Key::Backspace,
        mods: Mods {
            logo: cfg!(target_os = "macos"),
            ctrl: !cfg!(target_os = "macos"),
            ..Mods::default()
        },
    });
    settle(window);
}

#[test]
fn pin_and_background_close_after_reorder() {
    let (_dir, mut window) = demo();
    let pin = rect_of(&window, |e| e.help.as_deref() == Some("Pinned"));
    click_at(&mut window, pin);
    check(&window.state.workspace(), INITIAL, "api", 0);
    let rotate = rect_of(&window, |e| e.text.as_deref() == Some("Move first to end"));
    click_at(&mut window, rotate);
    check(&window.state.workspace(), ROTATED, "api", 1);
    let close = window
        .elements()
        .into_iter()
        .filter(|e| e.help.as_deref() == Some("Close"))
        .min_by(|a, b| a.rect[0].total_cmp(&b.rect[0]))
        .unwrap()
        .rect;
    click_at(&mut window, close);
    check(
        &window.state.workspace(),
        &["forge", "notes", "api"],
        "api",
        2,
    );
    assert!(shows(&window, "3 tabs open"));
}

#[test]
fn shortcut_rechecks_pin() {
    let (_dir, mut window) = demo();
    let label = rect_of(&window, |e| e.text.as_deref() == Some("ledger-api"));
    click_at(&mut window, label);
    press(&mut window);
    check(&window.state.workspace(), INITIAL, "api", 1);
}

#[test]
fn shortcut_closes_selected_once() {
    let (_dir, mut window) = demo();
    let label = rect_of(&window, |e| e.text.as_deref() == Some("harbor-docs"));
    click_at(&mut window, label);
    check(&window.state.workspace(), INITIAL, "docs", 1);
    press(&mut window);
    check(
        &window.state.workspace(),
        &["api", "forge", "notes"],
        "forge",
        2,
    );
    assert!(shows(&window, "3 tabs open"));
}
