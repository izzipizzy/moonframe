//! A spinning icon turns in GPUI's scene via `TimedTransformation`: it asks
//! for no view re-renders while spinning, and a change still draws.

use super::*;

/// A spinner, a row that never changes, and a row whose class a click flips.
const SPINNER: &str = r#"
return mod {
    init = function() return { log = "", on = false } end,
    update = function(state, msg)
        if msg == "flip" then
            state.on = not state.on
            logged(state, "flip")
        end
    end,
    view = function(state)
        return shell(state, ui.column { grow = true,
            ui.icon { "loader", spin = true },
            ui.row { class = "still", ui.text "a", ui.text "b", ui.text "c" },
            ui.row { class = "flip", msg = "flip", ui.text "Flip" },
            ui.row { class = if state.on then "after" else "before", ui.text "d", ui.text "e", ui.text "f" },
        })
    end,
}"#;

impl Window<'_> {
    /// Delivers the next frame, as the display would, and returns how many
    /// next-frame callbacks ran.
    fn next_frame(&mut self) -> usize {
        let count = self.cx.update(|window, cx| window.simulate_next_frame(cx));
        self.cx.run_until_parked();
        count
    }
}

#[gpui_kit::test]
fn a_spinner_asks_for_no_view_frames_and_a_change_still_draws(cx: &mut TestAppContext) {
    let mut window = open(cx, SPINNER);
    // Drain any post-open callbacks; afterwards the spinner schedules none.
    window.next_frame();
    for _ in 0..3 {
        assert_eq!(
            window.next_frame(),
            0,
            "the spinner turns in the scene without asking for view frames"
        );
    }
    assert!(window.shows("still"));

    let flip = window.bounds("flip").center();
    window.cx.simulate_mouse_move(flip, None, Modifiers::none());
    window.cx.simulate_click(flip, Modifiers::none());
    window.cx.run_until_parked();
    window.next_frame();
    assert_eq!(window.log(), "|flip");
    assert!(window.shows("after"), "the change is drawn");
    assert!(!window.shows("before"));

    for _ in 0..3 {
        assert_eq!(
            window.next_frame(),
            0,
            "and afterwards the spinner still asks for no view frames"
        );
    }
    assert!(window.shows("after"));
}
