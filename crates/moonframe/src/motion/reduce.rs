//! Reduce motion: while on, panes and named states jump to their end look
//! instead of playing their transition. The app turns it on from the
//! system's accessibility setting through [`set_reduced`]; the environment
//! variable `MOONFRAME_REDUCE_MOTION=1` turns it on at start.
//!
//! The switch is process-wide, like slow motion.

use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

static REDUCED: AtomicBool = AtomicBool::new(false);

fn from_env() -> bool {
    static ENV: OnceLock<bool> = OnceLock::new();
    *ENV.get_or_init(|| {
        std::env::var("MOONFRAME_REDUCE_MOTION")
            .is_ok_and(|value| !matches!(value.as_str(), "" | "0" | "false"))
    })
}

/// Turns reduced motion on or off.
pub(crate) fn set_reduced(reduced: bool) {
    REDUCED.store(reduced, Ordering::Relaxed);
}

/// Whether transitions should be skipped.
pub(crate) fn is_reduced() -> bool {
    REDUCED.load(Ordering::Relaxed) || from_env()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_turns_reduced_motion_on_and_off() {
        set_reduced(true);
        assert!(is_reduced());
        set_reduced(false);
        assert_eq!(is_reduced(), from_env());
    }
}
