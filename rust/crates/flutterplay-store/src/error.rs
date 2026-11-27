// SPDX-License-Identifier: GPL-3.0-or-later
//! Error types for the SQLite stores and migrations.

use thiserror::Error;

/// Error values that the SQLite stores return.
#[derive(Debug, Error)]
pub enum StoreError {
    /// SQLite returned an error.
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// The database has a schema version that is newer than the migrations of this program.
    #[error("The database has schema version {current}. This program knows version {known}.")]
    NewerSchemaVersion { current: i64, known: usize },

    /// A caller tried to use a store before opening a database.
    #[error("The store does not have an open database.")]
    NotOpen,

    /// The operating system random generator failed.
    #[error("Random generator error: {0}")]
    Random(String),
}

/// Result alias for store operations.
pub type StoreResult<T> = Result<T, StoreError>;
