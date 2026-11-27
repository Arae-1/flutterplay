// SPDX-License-Identifier: GPL-3.0-or-later
//! Scrobble queue in the application database (`app.sqlite`).

use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{PROFILE_MIGRATIONS, open_sqlite};

/// A play that waits for the server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingScrobble {
    /// Row identifier. A later play has a higher number.
    pub id: i64,
    pub song_id: String,
    /// Time at which the play started, in milliseconds since 1 January 1970.
    pub played_at_ms: i64,
}

/// Plays that the server has not accepted yet. They are stored in `app.sqlite`.
/// Older versions kept pending plays here. Now the write queue in the library cache keeps them.
/// This type is not thread safe. Use it on one thread only.
#[derive(Debug, Default)]
pub struct ScrobbleStore {
    conn: Option<Connection>,
    last_error: String,
}

impl ScrobbleStore {
    /// Create a closed scrobble store.
    pub fn new() -> Self {
        Self::default()
    }

    fn conn(&self) -> StoreResult<&Connection> {
        self.conn.as_ref().ok_or(StoreError::NotOpen)
    }

    fn fail<T>(&mut self, err: StoreError) -> StoreResult<T> {
        self.last_error = err.to_string();
        Err(err)
    }

    /// Open or create the database file and apply migrations.
    /// Pass `":memory:"` to open a database in memory.
    pub fn open(&mut self, path: impl AsRef<Path>) -> StoreResult<()> {
        self.close();
        self.last_error.clear();
        match open_sqlite(path, PROFILE_MIGRATIONS) {
            Ok(conn) => {
                self.conn = Some(conn);
                Ok(())
            }
            Err(err) => {
                self.last_error = err.to_string();
                Err(err)
            }
        }
    }

    /// Open a new in-memory database and apply migrations.
    pub fn open_in_memory(&mut self) -> StoreResult<()> {
        self.open(":memory:")
    }

    /// Close the database connection when open.
    pub fn close(&mut self) {
        self.conn = None;
    }

    /// Return the text of the last error, or an empty string when the last operation worked.
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    /// Store a play for a profile and return the row id.
    pub fn add(&mut self, profile_id: &str, song_id: &str, played_at_ms: i64) -> StoreResult<i64> {
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "INSERT INTO scrobble(profile_id, song_id, played_at) VALUES(?1, ?2, ?3)",
                params![profile_id, song_id, played_at_ms],
            )
            .map(|_| conn.last_insert_rowid())
            .map_err(StoreError::from)
        };
        match result {
            Ok(id) => {
                self.last_error.clear();
                Ok(id)
            }
            Err(err) => self.fail(err),
        }
    }

    /// Return at most `limit` plays of a profile in the order in which they were stored.
    pub fn pending(&self, profile_id: &str, limit: i32) -> StoreResult<Vec<PendingScrobble>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, song_id, played_at FROM scrobble WHERE profile_id = ?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![profile_id, limit], |row| {
            Ok(PendingScrobble {
                id: row.get(0)?,
                song_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                played_at_ms: row.get(2)?,
            })
        })?;

        let mut result = Vec::new();
        for item in rows {
            result.push(item?);
        }
        Ok(result)
    }

    /// Return the number of pending plays for a profile.
    pub fn count(&self, profile_id: &str) -> StoreResult<i32> {
        let conn = self.conn()?;
        let count: i32 = conn.query_row(
            "SELECT COUNT(*) FROM scrobble WHERE profile_id = ?1",
            [profile_id],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Remove a play after the server has taken it.
    pub fn remove(&mut self, id: i64) -> StoreResult<()> {
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute("DELETE FROM scrobble WHERE id = ?1", [id])
                .map(|_| ())
                .map_err(StoreError::from)
        };
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }
}
