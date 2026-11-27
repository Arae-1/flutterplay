// SPDX-License-Identifier: GPL-3.0-or-later
//! Local copy of the play queue (`play_queue_copy`) in the library cache.

use std::collections::HashMap;

use flutterplay_types::{ServerPlayQueue, Song};
use rusqlite::{OptionalExtension, Row, params};
use serde_json::Value;

use crate::error::StoreResult;
use crate::library_store::LibraryStore;

/// Last play queue of the user, stored locally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayQueueCopy {
    pub song_ids: Vec<String>,
    /// Index of the current song, or -1 when the queue is empty.
    pub current_index: i32,
    /// Position in the current song, in milliseconds.
    pub position_ms: i64,
    /// Milliseconds since 1 January 1970. Zero when nothing is stored.
    pub saved_at_ms: i64,
}

impl Default for PlayQueueCopy {
    fn default() -> Self {
        Self {
            song_ids: Vec::new(),
            current_index: -1,
            position_ms: 0,
            saved_at_ms: 0,
        }
    }
}

impl PlayQueueCopy {
    /// Return true when the copy holds no song ids.
    pub fn is_empty(&self) -> bool {
        self.song_ids.is_empty()
    }
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

/// Read and write the `play_queue_copy` table on `LibraryStore`.
pub struct PlayQueueCopyStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> PlayQueueCopyStore<'a> {
    /// Create a play queue copy store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Replace the stored queue copy. An empty queue deletes the stored copy.
    pub fn save(&self, copy: &PlayQueueCopy) -> StoreResult<()> {
        let conn = self.library.connection()?;
        if copy.is_empty() {
            conn.execute("DELETE FROM play_queue_copy", [])?;
            return Ok(());
        }
        let json = serde_json::to_string(&copy.song_ids).unwrap_or_else(|_| "[]".to_owned());
        conn.execute(
            "INSERT OR REPLACE INTO play_queue_copy(id, song_ids, current_index, position_ms, saved_at) \
             VALUES(1, ?1, ?2, ?3, ?4)",
            params![json, copy.current_index, copy.position_ms, copy.saved_at_ms],
        )?;
        Ok(())
    }

    /// Return the stored queue copy, or an empty copy when absent or invalid.
    pub fn load(&self) -> StoreResult<PlayQueueCopy> {
        let conn = self.library.connection()?;
        let row = conn
            .query_row(
                "SELECT song_ids, current_index, position_ms, saved_at FROM play_queue_copy WHERE id = 1",
                [],
                |row| {
                    Ok((
                        text_col(row, 0)?,
                        row.get::<_, i32>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()?;

        let Some((song_ids_json, current_index, raw_position_ms, saved_at_ms)) = row else {
            return Ok(PlayQueueCopy::default());
        };

        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&song_ids_json) else {
            return Ok(PlayQueueCopy::default());
        };
        let mut song_ids = Vec::with_capacity(items.len());
        for item in items {
            let Value::String(id) = item else {
                return Ok(PlayQueueCopy::default());
            };
            if id.is_empty() {
                return Ok(PlayQueueCopy::default());
            }
            song_ids.push(id);
        }

        Ok(PlayQueueCopy {
            song_ids,
            current_index,
            position_ms: raw_position_ms.max(0),
            saved_at_ms,
        })
    }

    /// Restore a `ServerPlayQueue` from a queue copy and known songs from the library cache.
    /// Leave out the song ids that are not in `known`. Keep the duplicate ids.
    /// Adjust `current_index`. Reset `position_ms` to 0 when the current song is absent.
    pub fn to_queue(copy: &PlayQueueCopy, known: &[Song]) -> ServerPlayQueue {
        let by_id: HashMap<&str, &Song> =
            known.iter().map(|song| (song.id.as_str(), song)).collect();
        let mut queue = ServerPlayQueue::default();
        let mut next: i32 = -1;
        let mut current_kept = false;

        for (index, id) in copy.song_ids.iter().enumerate() {
            let Some(&song) = by_id.get(id.as_str()) else {
                continue;
            };
            if index as i32 >= copy.current_index && next < 0 {
                next = queue.songs.len() as i32;
                current_kept = index as i32 == copy.current_index;
            }
            queue.songs.push(song.clone());
        }

        if queue.songs.is_empty() {
            return queue;
        }
        queue.current_index = if next >= 0 {
            next
        } else {
            queue.songs.len() as i32 - 1
        };
        queue.position_ms = if current_kept { copy.position_ms } else { 0 };
        queue
    }
}
