//! Moonbase: a local-first personal knowledge base and second brain, usable as
//! a Rust library, a JSON CLI, and an embeddable Moonframe entry.
//!
//! # Embedding in another Moonframe app (such as Moonmail)
//!
//! Register Moonbase on your [`moonframe::Moonframe`] builder:
//!
//! ```no_run
//! # #[cfg(feature = "embed")]
//! # {
//! let app = moonframe::Moonframe::new("moonmail");
//! let app = moonbase::install(app);
//! # let _ = app;
//! # }
//! ```
//!
//! Then mount it from any Luau view — for example inside an activity bar pane:
//!
//! ```lua
//! ui.mount "moonbase:app"
//! ```
//!
//! The `moonbase:app` entry ships its own Luau UI (Library, Journal, and
//! Workspace layouts), custom components, scoped rules over the host's theme
//! colors, and an on-demand `moonbase:app` native notes provider so it starts
//! only when opened.

// keep-sorted start
pub mod cli;
#[cfg(feature = "embed")]
pub mod embed;
// keep-sorted end

#[cfg(feature = "embed")]
pub use embed::{
    ENTRY_ID, ENTRY_NAME, ENTRY_NAMESPACE, EmbedFiles, EmbedOptions, NotesProvider, install,
    install_into, install_with,
};
pub use moonframe_notes::{
    self, Error, ImportReport, Index, Order, Progress, Renamed, Report, Saved, Vault, ulid,
};
