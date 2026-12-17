//! Interactive Moonframe Studio in a disposable project.
use moonframe_rune::Moonframe;
#[path = "../../moonframe/examples/live_studio/edit.rs"]
mod edit;
#[path = "../../moonframe/examples/live_studio/host.rs"]
mod host;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "../../moonframe/examples/live_studio/matrix.rs"]
mod matrix;
#[path = "../../moonframe/examples/live_studio/project.rs"]
mod project;
#[path = "../../moonframe/examples/live_studio/review.rs"]
mod review;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "../../moonframe/examples/live_studio/shell.rs"]
mod shell;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "../../moonframe/examples/live_studio/tests.rs"]
mod tests;
include!("../../moonframe/examples/live_studio/run.rs");
