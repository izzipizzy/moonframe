//! Interactive Moonframe Studio in a disposable project.
use moonframe::Moonframe;
#[path = "live_studio/edit.rs"]
mod edit;
#[path = "live_studio/host.rs"]
mod host;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "live_studio/matrix.rs"]
mod matrix;
#[path = "live_studio/project.rs"]
mod project;
#[path = "live_studio/review.rs"]
mod review;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "live_studio/shell.rs"]
mod shell;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "live_studio/tests.rs"]
mod tests;
include!("live_studio/run.rs");
