//! Opt-in Cairn review with Rune. Run with --no-user in a private terminal.
use moonframe_rune::Moonframe;
#[path = "../../moonframe/examples/cairn_review/console.rs"]
mod console;
#[path = "../../moonframe/examples/review/controller.rs"]
mod review_controller;
include!("../../moonframe/examples/cairn_review/run.rs");
