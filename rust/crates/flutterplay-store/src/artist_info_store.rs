// SPDX-License-Identifier: GPL-3.0-or-later
//! Cached artist information (`artist_info`) in the library cache.

use flutterplay_types::{ArtistInfo, musicbrainz_artist_url};
use rusqlite::{OptionalExtension, Row, params};
use serde_json::Value;

use crate::error::StoreResult;
use crate::library_store::LibraryStore;

/// Cached information about one artist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoredArtistInfo {
    pub biography: String,
    pub last_fm_url: String,
    pub musicbrainz_id: String,
    pub similar_ids: Vec<String>,
    /// The time in milliseconds since 1 January 1970. Zero when the cache holds nothing about the artist.
    pub fetched_at_ms: i64,
}

impl StoredArtistInfo {
    /// Return true when the cache holds a stored answer for this artist.
    pub fn is_stored(&self) -> bool {
        self.fetched_at_ms > 0
    }

    /// Return the MusicBrainz address of the artist, or empty when no id is stored.
    pub fn musicbrainz_url(&self) -> String {
        musicbrainz_artist_url(&self.musicbrainz_id)
    }

    /// Return true when the stored answer holds nothing to show.
    pub fn is_empty(&self) -> bool {
        self.biography.is_empty()
            && self.last_fm_url.is_empty()
            && self.musicbrainz_id.is_empty()
            && self.similar_ids.is_empty()
    }
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

/// Read and write the `artist_info` table on `LibraryStore`.
pub struct ArtistInfoStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> ArtistInfoStore<'a> {
    /// Create an artist info store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Replace the stored information of an artist.
    /// An empty `ArtistInfo` still stores a row with `fetched_at_ms`.
    pub fn save(&self, artist_id: &str, info: &ArtistInfo, fetched_at_ms: i64) -> StoreResult<()> {
        let ids: Vec<&str> = info
            .similar_artists
            .iter()
            .map(|artist| artist.id.as_str())
            .collect();
        let json = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_owned());

        let conn = self.library.connection()?;
        conn.execute(
            "INSERT OR REPLACE INTO artist_info(artist_id, biography, last_fm_url, musicbrainz_id, similar_ids, fetched_at) \
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                artist_id,
                info.biography,
                info.last_fm_url,
                info.musicbrainz_id,
                json,
                fetched_at_ms,
            ],
        )?;
        Ok(())
    }

    /// Return the stored information of an artist, or an unstored value when absent or invalid.
    pub fn load(&self, artist_id: &str) -> StoreResult<StoredArtistInfo> {
        let conn = self.library.connection()?;
        let row = conn
            .query_row(
                "SELECT biography, last_fm_url, musicbrainz_id, similar_ids, fetched_at FROM artist_info WHERE artist_id = ?1",
                [artist_id],
                |row| {
                    Ok((
                        text_col(row, 0)?,
                        text_col(row, 1)?,
                        text_col(row, 2)?,
                        text_col(row, 3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;

        let Some((biography, last_fm_url, musicbrainz_id, similar_json, fetched_at_ms)) = row
        else {
            return Ok(StoredArtistInfo::default());
        };

        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&similar_json) else {
            return Ok(StoredArtistInfo::default());
        };
        let mut similar_ids = Vec::with_capacity(items.len());
        for item in items {
            let Value::String(id) = item else {
                return Ok(StoredArtistInfo::default());
            };
            if id.is_empty() {
                return Ok(StoredArtistInfo::default());
            }
            similar_ids.push(id);
        }

        Ok(StoredArtistInfo {
            biography,
            last_fm_url,
            musicbrainz_id,
            similar_ids,
            fetched_at_ms,
        })
    }
}
