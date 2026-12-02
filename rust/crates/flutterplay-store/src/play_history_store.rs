// SPDX-License-Identifier: GPL-3.0-or-later
//! Play history table in the library cache.

use std::collections::HashMap;

use flutterplay_types::Song;
use rusqlite::{Row, params};

use crate::error::StoreResult;
use crate::library_store::LibraryStore;
use crate::sort::{SortSpec, sort_field, sort_text};

/// One play in the history.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayHistoryEntry {
    /// Row identifier. A later play has a higher number.
    pub id: i64,
    /// Time at which the play started, in milliseconds since 1 January 1970.
    pub played_at_ms: i64,
    /// Copy of the display fields of the song.
    pub song: Song,
}

/// True when both lists hold the same plays in the same order. The data of the songs may differ.
pub fn same_plays(a: &[PlayHistoryEntry], b: &[PlayHistoryEntry]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.id == y.id)
}

fn order_of(sort: &SortSpec) -> String {
    let direction = if sort.descending { " DESC" } else { " ASC" };
    match sort.field.as_str() {
        sort_field::TITLE => format!("title_key{direction}, id DESC"),
        sort_field::ARTIST => {
            format!("artist_key{direction}, album_key, title_key, id DESC")
        }
        sort_field::ALBUM => format!("album_key{direction}, title_key, id DESC"),
        sort_field::YEAR => format!("(year = 0), year{direction}, title_key, id DESC"),
        sort_field::DURATION => format!("duration_ms{direction}, title_key, id DESC"),
        _ => format!("played_at{direction}, id{direction}"),
    }
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

/// Read and write the `play_history` table on `LibraryStore`.
pub struct PlayHistoryStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> PlayHistoryStore<'a> {
    /// Maximum number of entries kept in `play_history`.
    pub const MAX_ENTRIES: i32 = 5000;

    /// Create a play history store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Add a play to `play_history` without deleting older entries.
    pub fn add(&self, song: &Song, played_at_ms: i64) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute(
            "INSERT INTO play_history(played_at, song_id, title, album_id, album_name, artist_id, artist_name, \
             duration_ms, year, cover_art_id, title_key, artist_key, album_key) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                played_at_ms,
                song.id,
                song.title,
                song.album_id,
                song.album_name,
                song.artist_id,
                song.artist_name,
                song.duration_ms,
                song.year,
                song.cover_art_id,
                sort_text(&song.title),
                sort_text(&song.artist_name),
                sort_text(&song.album_name),
            ],
        )?;
        Ok(())
    }

    /// Remove the oldest plays beyond `max_entries`.
    pub fn trim_to(&self, max_entries: i32) -> StoreResult<()> {
        let conn = self.library.connection()?;
        if max_entries <= 0 {
            conn.execute("DELETE FROM play_history", [])?;
        } else {
            conn.execute(
                "DELETE FROM play_history WHERE id <= (SELECT id FROM play_history ORDER BY id DESC LIMIT 1 OFFSET ?1)",
                [max_entries],
            )?;
        }
        Ok(())
    }

    /// Return all plays in the order requested by `sort`.
    pub fn entries(&self, sort: &SortSpec) -> StoreResult<Vec<PlayHistoryEntry>> {
        let conn = self.library.connection()?;
        let sql = format!(
            "SELECT id, played_at, song_id, title, album_id, album_name, artist_id, artist_name, duration_ms, year, cover_art_id \
             FROM play_history ORDER BY {}",
            order_of(sort)
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let song = Song {
                id: text_col(row, 2)?,
                title: text_col(row, 3)?,
                album_id: text_col(row, 4)?,
                album_name: text_col(row, 5)?,
                artist_id: text_col(row, 6)?,
                artist_name: text_col(row, 7)?,
                duration_ms: row.get(8)?,
                year: row.get(9)?,
                cover_art_id: text_col(row, 10)?,
                ..Song::default()
            };
            Ok(PlayHistoryEntry {
                id: row.get(0)?,
                played_at_ms: row.get(1)?,
                song,
            })
        })?;

        let mut entries = Vec::new();
        for item in rows {
            entries.push(item?);
        }
        Ok(entries)
    }

    /// Return all plays in the order requested by `sort`. Each play shows the song from the library cache
    /// when the cache has it. A star or a new name then shows.
    /// If the cache does not have it, the play shows the copy that the history made at the play.
    pub fn entries_with_library_songs(
        &self,
        sort: &SortSpec,
    ) -> StoreResult<Vec<PlayHistoryEntry>> {
        let mut entries = self.entries(sort)?;
        let mut ids: Vec<String> = entries.iter().map(|entry| entry.song.id.clone()).collect();
        ids.sort_unstable();
        ids.dedup();
        let known: HashMap<String, Song> = self
            .library
            .songs_by_ids(&ids)?
            .into_iter()
            .map(|song| (song.id.clone(), song))
            .collect();
        for entry in &mut entries {
            if let Some(song) = known.get(&entry.song.id) {
                entry.song = song.clone();
            }
        }
        Ok(entries)
    }

    /// Return the total number of stored plays.
    pub fn count(&self) -> StoreResult<i32> {
        let conn = self.library.connection()?;
        let count: i32 =
            conn.query_row("SELECT COUNT(*) FROM play_history", [], |row| row.get(0))?;
        Ok(count)
    }

    /// Remove all plays from `play_history`.
    pub fn clear(&self) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute("DELETE FROM play_history", [])?;
        Ok(())
    }
}
