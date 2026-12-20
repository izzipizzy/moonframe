//! Opt-in Cairn review with GPUI. Run with --no-user in a private terminal.
use moonframe::Moonframe;
#[path = "cairn_review/console.rs"]
mod console;
#[path = "review/controller.rs"]
mod review_controller;
include!("cairn_review/run.rs");
