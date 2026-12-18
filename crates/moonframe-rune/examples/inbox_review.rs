//! Opt-in Inbox review with Rune. Run with --no-user in a private terminal.
use moonframe_rune::Moonframe;
#[path = "../../moonframe/examples/inbox_review/console.rs"]
mod console;
#[path = "../../moonframe/examples/review/controller.rs"]
mod review_controller;
include!("../../moonframe/examples/review/run.rs");

fn main() -> io::Result<ExitCode> {
    launch("inbox_review", "inbox-review", "Inbox Review")
}
