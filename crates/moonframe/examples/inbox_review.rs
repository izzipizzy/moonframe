//! Opt-in Inbox review with GPUI. Run with --no-user in a private terminal.
use moonframe::Moonframe;
#[path = "inbox_review/console.rs"]
mod console;
#[path = "review/controller.rs"]
mod review_controller;
include!("review/run.rs");

fn main() -> io::Result<ExitCode> {
    launch("inbox_review", "inbox-review", "Inbox Review")
}
