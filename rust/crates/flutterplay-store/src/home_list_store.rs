// SPDX-License-Identifier: GPL-3.0-or-later
//! Album lists of the Home page stored in the library cache.

use flutterplay_types::Album;
use rusqlite::{OptionalExtension, Row, params};

use crate::error::StoreResult;
use crate::library_store::LibraryStore;

/// Last album list of one type, as the server gave it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HomeList {
    pub albums: Vec<Album>,
    /// The time in milliseconds since 1 January 1970. Zero when the cache holds no list of this type.
    pub fetched_at_ms: i64,
}

impl HomeList {
    /// Return true when the cache holds a stored list for this type.
    pub fn is_stored(&self) -> bool {
        self.fetched_at_ms > 0
    }
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

/// Read and write the `home_list` and `home_list_state` tables on `LibraryStore`.
pub struct HomeListStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> HomeListStore<'a> {
    /// Create a home list store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Replace the list of a type.
    /// An empty slice records a list that the server gave with no albums.
    pub fn save(&self, kind: &str, albums: &[Album], fetched_at_ms: i64) -> StoreResult<()> {
        let conn = self.library.connection()?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM home_list WHERE kind = ?1", [kind])?;
        if !albums.is_empty() {
            let mut stmt = tx.prepare(
                "INSERT INTO home_list(kind, position, id, name, artist_id, artist_name, year, genre, \
                 song_count, duration_ms, cover_art_id, starred_at, rating) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for (position, album) in albums.iter().enumerate() {
                stmt.execute(params![
                    kind,
                    position as i32,
                    album.id,
                    album.name,
                    album.artist_id,
                    album.artist_name,
                    album.year,
                    album.genre,
                    album.song_count,
                    album.duration_ms,
                    album.cover_art_id,
                    album.starred_at,
                    album.rating,
                ])?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO home_list_state(kind, fetched_at) VALUES(?1, ?2)",
            params![kind, fetched_at_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Return the stored list of a type, or an empty unstored list when absent.
    pub fn load(&self, kind: &str) -> StoreResult<HomeList> {
        let conn = self.library.connection()?;
        let fetched_at_ms: Option<i64> = conn
            .query_row(
                "SELECT fetched_at FROM home_list_state WHERE kind = ?1",
                [kind],
                |row| row.get(0),
            )
            .optional()?;
        let Some(fetched_at_ms) = fetched_at_ms else {
            return Ok(HomeList::default());
        };

        let mut stmt = conn.prepare(
            "SELECT id, name, artist_id, artist_name, year, genre, song_count, duration_ms, \
             cover_art_id, starred_at, rating FROM home_list WHERE kind = ?1 ORDER BY position",
        )?;
        let rows = stmt.query_map([kind], |row| {
            Ok(Album {
                id: text_col(row, 0)?,
                name: text_col(row, 1)?,
                artist_id: text_col(row, 2)?,
                artist_name: text_col(row, 3)?,
                year: row.get(4)?,
                genre: text_col(row, 5)?,
                song_count: row.get(6)?,
                duration_ms: row.get(7)?,
                cover_art_id: text_col(row, 8)?,
                starred_at: text_col(row, 9)?,
                rating: row.get(10)?,
                ..Album::default()
            })
        })?;

        let mut albums = Vec::new();
        for item in rows {
            albums.push(item?);
        }
        Ok(HomeList {
            albums,
            fetched_at_ms,
        })
    }

    /// Mark every stored list as stale so the next online view asks the server again,
    /// while keeping the cached albums available for offline display.
    pub fn expire(&self) -> StoreResult<()> {
        let conn = self.library.connection()?;
        conn.execute("UPDATE home_list_state SET fetched_at = 0", [])?;
        Ok(())
    }
}
