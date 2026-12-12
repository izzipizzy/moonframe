//! SQLite FTS5 search projection. Owns a dedicated, rebuildable database.

// keep-sorted start
mod error;
mod parser;
mod sqlite;
// keep-sorted end

pub use {
    error::{Error, Result},
    parser::{QueryError, parse_query},
    sqlite::{SCHEMA_VERSION, SqliteIndex},
};
