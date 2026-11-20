// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite store for pending user write operations (`write_queue` table).

use araeplay_store::{LibraryStore, StoreError, StoreResult};
use araeplay_types::ItemKind;
use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};

use crate::offline_store::with_savepoint;

/// Operation kind stored in `write_queue`. Numeric values are persisted in SQLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WriteKind {
    #[default]
    Scrobble = 0,
    Star = 1,
    Unstar = 2,
    Rating = 3,
    PlayQueue = 4,
}

impl WriteKind {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Star,
            2 => Self::Unstar,
            3 => Self::Rating,
            4 => Self::PlayQueue,
            _ => Self::Scrobble,
        }
    }
}

/// One pending write row in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WriteRow {
    pub id: i64,
    pub kind: WriteKind,
    pub payload: Map<String, Value>,
    pub created_at: i64,
    pub attempts: i32,
    pub last_error: String,
    pub sending_since: i64,
}

/// Row counts of the pending write queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WriteCounts {
    pub total: i32,
    pub scrobbles: i32,
}

fn item_kind_num(kind: ItemKind) -> i32 {
    match kind {
        ItemKind::Song => 0,
        ItemKind::Album => 1,
        ItemKind::Artist => 2,
    }
}

/// Store for `write_queue` rows sharing the [`LibraryStore`] connection.
pub struct WriteQueueStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> WriteQueueStore<'a> {
    /// Maximum row age before pruning (30 days in milliseconds).
    pub const MAX_AGE_MS: i64 = 30 * 24 * 60 * 60 * 1000;
    /// Maximum number of queued rows kept.
    pub const MAX_ROWS: i32 = 5000;

    /// Create a write queue store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Run `body` inside a SQLite savepoint so library and queue writes commit or roll back together.
    pub fn atomically<R>(
        library: &LibraryStore,
        body: impl FnOnce() -> StoreResult<R>,
    ) -> StoreResult<R> {
        let conn = library.connection()?;
        with_savepoint(conn, "write_queue", body)
    }

    /// Run `body` with mutable access to `library` inside a SQLite savepoint.
    pub fn atomically_mut<R>(
        library: &mut LibraryStore,
        body: impl FnOnce(&mut LibraryStore) -> StoreResult<R>,
    ) -> StoreResult<R> {
        library
            .connection()?
            .execute_batch("SAVEPOINT write_queue_mut")?;
        match body(library) {
            Ok(val) => {
                library
                    .connection()?
                    .execute_batch("RELEASE SAVEPOINT write_queue_mut")?;
                Ok(val)
            }
            Err(err) => {
                if let Ok(conn) = library.connection() {
                    let _ = conn.execute_batch(
                        "ROLLBACK TO SAVEPOINT write_queue_mut; RELEASE SAVEPOINT write_queue_mut",
                    );
                }
                Err(err)
            }
        }
    }

    fn insert(
        &self,
        kind: WriteKind,
        key: &str,
        payload: Value,
        now_ms: i64,
        replace_same_key: bool,
    ) -> StoreResult<()> {
        Self::atomically(self.library, || {
            let conn = self.library.connection()?;
            if replace_same_key {
                let star_family = kind == WriteKind::Star || kind == WriteKind::Unstar;
                let kinds = if star_family {
                    "kind IN (1, 2)".to_owned()
                } else {
                    format!("kind = {}", kind as i32)
                };
                let sql = format!("DELETE FROM write_queue WHERE {kinds} AND key = ?1");
                conn.execute(&sql, [key])?;
            } else {
                let exists = conn
                    .query_row(
                        "SELECT 1 FROM write_queue WHERE kind = ?1 AND key = ?2 LIMIT 1",
                        params![kind as i32, key],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some();
                if exists {
                    return Ok(());
                }
            }
            let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_owned());
            conn.execute(
                "INSERT INTO write_queue(kind, key, payload, created_at) VALUES(?1, ?2, ?3, ?4)",
                params![kind as i32, key, text, now_ms],
            )?;
            Ok(())
        })?;
        self.prune(now_ms, Self::MAX_AGE_MS, Self::MAX_ROWS)?;
        Ok(())
    }

    /// Queue a scrobble, ignoring exact `(song_id, played_at_ms)` duplicates.
    pub fn add_scrobble(&self, song_id: &str, played_at_ms: i64, now_ms: i64) -> StoreResult<()> {
        let payload = json!({
            "song": song_id,
            "time": played_at_ms,
        });
        let key = format!("{song_id}@{played_at_ms}");
        self.insert(WriteKind::Scrobble, &key, payload, now_ms, false)
    }

    /// Queue a star or unstar change, replacing any queued star or unstar for the same item.
    pub fn add_star(
        &self,
        kind: ItemKind,
        item_id: &str,
        starred: bool,
        now_ms: i64,
    ) -> StoreResult<()> {
        let kind_num = item_kind_num(kind);
        let payload = json!({
            "item": item_id,
            "itemKind": kind_num,
        });
        let key = format!("{kind_num}:{item_id}");
        self.insert(
            if starred {
                WriteKind::Star
            } else {
                WriteKind::Unstar
            },
            &key,
            payload,
            now_ms,
            true,
        )
    }

    /// Queue a song rating change, replacing any queued rating for the same song.
    pub fn add_rating(&self, song_id: &str, rating: i32, now_ms: i64) -> StoreResult<()> {
        let payload = json!({
            "song": song_id,
            "rating": rating,
        });
        self.insert(WriteKind::Rating, song_id, payload, now_ms, true)
    }

    /// Queue a play queue save, replacing any previously queued play queue save.
    pub fn add_play_queue(
        &self,
        song_ids: &[String],
        current_index: i32,
        position_ms: i64,
        now_ms: i64,
    ) -> StoreResult<()> {
        let payload = json!({
            "songs": song_ids,
            "index": current_index,
            "position": position_ms,
        });
        self.insert(WriteKind::PlayQueue, "queue", payload, now_ms, true)
    }

    /// Return up to `limit` queued rows with `id > after_id`, ordered by `id`.
    pub fn rows_after(&self, after_id: i64, limit: i32) -> StoreResult<Vec<WriteRow>> {
        let conn = self.library.connection()?;
        let mut stmt = conn.prepare(
            "SELECT id, kind, payload, created_at, attempts, last_error, sending_since \
             FROM write_queue WHERE id > ?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![after_id, limit], |row| {
            let payload_text: String = row.get(2)?;
            let payload = serde_json::from_str::<Value>(&payload_text)
                .ok()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            Ok(WriteRow {
                id: row.get(0)?,
                kind: WriteKind::from_i32(row.get(1)?),
                payload,
                created_at: row.get(3)?,
                attempts: row.get(4)?,
                last_error: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                sending_since: row.get::<_, Option<i64>>(6)?.unwrap_or(0),
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(StoreError::from)
    }

    /// Delete the queued row with `id`.
    pub fn remove(&self, id: i64) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute("DELETE FROM write_queue WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Mark row `id` as currently in flight.
    pub fn mark_sending(&self, id: i64, now_ms: i64) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute(
            "UPDATE write_queue SET sending_since = ?1 WHERE id = ?2",
            params![now_ms, id],
        )?;
        Ok(())
    }

    /// Remove scrobble rows left in flight by a previous run and return the deleted count.
    pub fn remove_unanswered_scrobbles(&self) -> StoreResult<i32> {
        let conn = self.library.connection()?;
        let removed = conn.execute(
            "DELETE FROM write_queue WHERE kind = 0 AND sending_since IS NOT NULL",
            [],
        )?;
        Ok(removed as i32)
    }

    /// Record a failed send attempt, incrementing `attempts` when `refused` is `true`.
    pub fn record_failure(&self, id: i64, code: &str, refused: bool) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute(
            "UPDATE write_queue SET attempts = attempts + ?1, last_error = ?2, sending_since = NULL WHERE id = ?3",
            params![i32::from(refused), code, id],
        )?;
        Ok(())
    }

    /// Remove rows older than `max_age_ms` and excess rows above `max_rows` (oldest scrobbles first).
    pub fn prune(&self, now_ms: i64, max_age_ms: i64, max_rows: i32) -> StoreResult<i32> {
        let before = self.counts()?.total;
        Self::atomically(self.library, || {
            let conn = self.library.connection()?;
            conn.execute(
                "DELETE FROM write_queue WHERE created_at < ?1",
                [now_ms - max_age_ms],
            )?;
            let excess = self.counts()?.total - max_rows;
            if excess <= 0 {
                return Ok(());
            }
            conn.execute(
                "DELETE FROM write_queue WHERE id IN (SELECT id FROM write_queue WHERE kind = 0 ORDER BY id LIMIT ?1)",
                [excess],
            )?;
            let left = self.counts()?.total - max_rows;
            if left > 0 {
                conn.execute(
                    "DELETE FROM write_queue WHERE id IN (SELECT id FROM write_queue ORDER BY id LIMIT ?1)",
                    [left],
                )?;
            }
            Ok(())
        })?;
        Ok(before - self.counts()?.total)
    }

    /// Return total and scrobble row counts.
    pub fn counts(&self) -> StoreResult<WriteCounts> {
        let conn = self.library.connection()?;
        conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(kind = 0), 0) FROM write_queue",
            [],
            |row| {
                Ok(WriteCounts {
                    total: row.get(0)?,
                    scrobbles: row.get(1)?,
                })
            },
        )
        .map_err(StoreError::from)
    }
}
