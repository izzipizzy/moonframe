//! Unified opt-in `--agent` / `--agent-stdio` / `--agent-socket <path>`
//! attachment for Moonframe windows.

// keep-sorted start
mod cli;
mod discover;
mod review;
mod session;
// keep-sorted end

#[allow(unused_imports)]
pub use cli::{AgentConfig, AgentTransport, attach, causal_window_agent, parse_cli};
use cli::{MAX_GOAL_BYTES, current_pick};
#[allow(unused_imports)]
pub(crate) use cli::{RecordedPick, is_active, record_pick};
