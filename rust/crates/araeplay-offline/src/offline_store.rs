// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite store for offline pins, file states, and cached lyrics.

use std::collections::{HashMap, HashSet};

use araeplay_store::{LibraryStore, StoreError, StoreResult};
use araeplay_types::{LyricCue, LyricLine, StructuredLyrics};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

use crate::offline_error::OfflineError;
use crate::runtime::system_now_ms;

fn invalid_argument(message: &str) -> StoreError {
    StoreError::Sqlite(rusqlite::Error::ToSqlConversionFailure(Box::new(
        std::io::Error::new(std::io::ErrorKind::InvalidInput, message),
    )))
}

const FILE_COLUMNS: &str = "song_id, state, remote, path, size, suffix, content_type, quality, \
    server_size, server_suffix, server_marker, bytes_done, requested_at, finished_at, error, part_validator";

const IS_MEMBER: &str = "song_id IN (SELECT song_id FROM offline_pin_member)";

const PIN_COLUMNS: &str = "p.kind, p.item_id, p.name, p.cover_art_id, p.pinned_at, \
    COUNT(m.song_id), \
    COALESCE(SUM(f.path <> ''), 0), \
    COALESCE(SUM(f.state IN (0, 1)), 0), \
    COALESCE(SUM(f.state = 3), 0), \
    COALESCE(SUM(f.remote = 1), 0), \
    COALESCE(SUM(f.remote = 2), 0), \
    COALESCE(SUM(CASE WHEN f.path <> '' THEN f.size ELSE 0 END), 0)";

const PIN_FROM: &str = "offline_pin p LEFT JOIN offline_pin_member m ON m.kind = p.kind AND m.item_id = p.item_id \
    LEFT JOIN offline_file f ON f.song_id = m.song_id";

/// Target kind of an offline pin. Numeric values are stored in SQLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PinKind {
    #[default]
    Song = 0,
    Album = 1,
    Playlist = 2,
}

impl PinKind {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Album,
            2 => Self::Playlist,
            _ => Self::Song,
        }
    }
}

/// Transfer state of an offline song file. Numeric values are stored in SQLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FileState {
    #[default]
    Queued = 0,
    Downloading = 1,
    Ready = 2,
    Failed = 3,
}

impl FileState {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Downloading,
            2 => Self::Ready,
            3 => Self::Failed,
            _ => Self::Queued,
        }
    }
}

/// Server synchronization state of an offline song file. Numeric values are stored in SQLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RemoteState {
    #[default]
    Current = 0,
    Changed = 1,
    Missing = 2,
}

impl RemoteState {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Changed,
            2 => Self::Missing,
            _ => Self::Current,
        }
    }
}

/// Server metadata recorded when a file finished downloading.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerFileInfo {
    pub size: i64,
    pub suffix: String,
    pub marker: String,
}

/// Database record of one song file in the offline cache.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfflineFile {
    pub song_id: String,
    pub state: FileState,
    pub remote: RemoteState,
    /// Relative to the profile folder. Empty until a complete file is on disk.
    pub path: String,
    pub size: i64,
    pub suffix: String,
    pub content_type: String,
    pub quality: String,
    pub server: ServerFileInfo,
    pub bytes_done: i64,
    pub requested_at: i64,
    pub finished_at: i64,
    pub error: OfflineError,
    pub part_validator: String,
}

impl OfflineFile {
    /// Return `true` when a complete file path is recorded.
    pub fn has_file(&self) -> bool {
        !self.path.is_empty()
    }
}

/// Summary counts and byte totals of needed offline files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OfflineFileCounts {
    pub queued: i32,
    pub downloading: i32,
    pub ready: i32,
    pub failed: i32,
    pub ready_bytes: i64,
    pub pending_bytes: i64,
}

/// Metadata of a completed download ready to be committed in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FinishedFile {
    pub song_id: String,
    pub path: String,
    pub size: i64,
    pub suffix: String,
    pub content_type: String,
    pub quality: String,
    pub server: ServerFileInfo,
}

/// Pinned item summary with aggregated song state counts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfflinePin {
    pub kind: PinKind,
    pub item_id: String,
    pub name: String,
    pub cover_art_id: String,
    pub pinned_at: i64,
    pub song_count: i32,
    pub playable_count: i32,
    pub pending_count: i32,
    pub failed_count: i32,
    pub changed_count: i32,
    pub missing_count: i32,
    pub bytes: i64,
}

/// Cached lyrics state of a needed song.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfflineLyrics {
    pub found: bool,
    pub source: String,
    pub lyrics: StructuredLyrics,
}

/// State of a needed song returned by [`OfflineStore::needed_songs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NeededSong {
    pub state: FileState,
    pub has_file: bool,
    pub error: OfflineError,
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

fn file_from_row(row: &Row<'_>) -> rusqlite::Result<OfflineFile> {
    Ok(OfflineFile {
        song_id: text_col(row, 0)?,
        state: FileState::from_i32(row.get(1)?),
        remote: RemoteState::from_i32(row.get(2)?),
        path: text_col(row, 3)?,
        size: row.get(4)?,
        suffix: text_col(row, 5)?,
        content_type: text_col(row, 6)?,
        quality: text_col(row, 7)?,
        server: ServerFileInfo {
            size: row.get(8)?,
            suffix: text_col(row, 9)?,
            marker: text_col(row, 10)?,
        },
        bytes_done: row.get(11)?,
        requested_at: row.get(12)?,
        finished_at: row.get(13)?,
        error: OfflineError::from_key(&text_col(row, 14)?),
        part_validator: text_col(row, 15)?,
    })
}

fn pin_from_row(row: &Row<'_>) -> rusqlite::Result<OfflinePin> {
    Ok(OfflinePin {
        kind: PinKind::from_i32(row.get(0)?),
        item_id: text_col(row, 1)?,
        name: text_col(row, 2)?,
        cover_art_id: text_col(row, 3)?,
        pinned_at: row.get(4)?,
        song_count: row.get(5)?,
        playable_count: row.get(6)?,
        pending_count: row.get(7)?,
        failed_count: row.get(8)?,
        changed_count: row.get(9)?,
        missing_count: row.get(10)?,
        bytes: row.get(11)?,
    })
}

pub(crate) fn with_savepoint<R>(
    conn: &Connection,
    name: &str,
    body: impl FnOnce() -> StoreResult<R>,
) -> StoreResult<R> {
    conn.execute_batch(&format!("SAVEPOINT {name}"))?;
    match body() {
        Ok(value) => {
            conn.execute_batch(&format!("RELEASE {name}"))?;
            Ok(value)
        }
        Err(err) => {
            let _ = conn.execute_batch(&format!("ROLLBACK TO {name}; RELEASE {name};"));
            Err(err)
        }
    }
}

/// Reads and writes `offline_pin`, `offline_pin_member`, `offline_file`, and `offline_lyrics`.
pub struct OfflineStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> OfflineStore<'a> {
    /// Create a store view backed by `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    fn conn(&self) -> StoreResult<&Connection> {
        self.library.connection()
    }

    fn string_column(&self, sql: &str, params: impl rusqlite::Params) -> StoreResult<Vec<String>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params, |row| text_col(row, 0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(StoreError::from)
    }

    fn files_where(
        &self,
        where_clause: &str,
        params: impl rusqlite::Params,
        tail: &str,
    ) -> StoreResult<Vec<OfflineFile>> {
        let conn = self.conn()?;
        let sql = format!("SELECT {FILE_COLUMNS} FROM offline_file WHERE {where_clause} {tail}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params, file_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(StoreError::from)
    }

    fn replace_members(
        conn: &Connection,
        kind: PinKind,
        item_id: &str,
        song_ids: &[String],
    ) -> StoreResult<()> {
        conn.execute(
            "DELETE FROM offline_pin_member WHERE kind = ?1 AND item_id = ?2",
            params![kind as i32, item_id],
        )?;
        let mut member_stmt = conn.prepare(
            "INSERT INTO offline_pin_member(kind, item_id, song_id, position) VALUES(?1, ?2, ?3, ?4)",
        )?;
        let mut record_stmt = conn.prepare(
            "INSERT OR IGNORE INTO offline_file(song_id, state, remote, path, size, suffix, content_type, quality, \
             server_size, server_suffix, server_marker, bytes_done, requested_at, finished_at, error) \
             VALUES(?1, 0, 0, '', 0, '', '', '', 0, '', '', 0, ?2, 0, '')",
        )?;
        let time = system_now_ms();
        let mut seen = HashSet::new();
        let mut position = 0i32;
        for song_id in song_ids {
            if song_id.is_empty() || !seen.insert(song_id.as_str()) {
                continue;
            }
            member_stmt.execute(params![kind as i32, item_id, song_id, position])?;
            position += 1;
            record_stmt.execute(params![song_id, time])?;
        }
        Ok(())
    }

    /// Pin an item or update an existing pin and replace its member songs.
    pub fn pin(
        &self,
        kind: PinKind,
        item_id: &str,
        name: &str,
        cover_art_id: &str,
        song_ids: &[String],
    ) -> StoreResult<()> {
        if item_id.is_empty() {
            return Err(invalid_argument("A pin needs an id."));
        }
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            conn.execute(
                "INSERT INTO offline_pin(kind, item_id, name, cover_art_id, pinned_at) VALUES(?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(kind, item_id) DO UPDATE SET name = excluded.name, cover_art_id = excluded.cover_art_id",
                params![kind as i32, item_id, name, cover_art_id, system_now_ms()],
            )?;
            Self::replace_members(conn, kind, item_id, song_ids)
        })
    }

    /// Pin a single song.
    pub fn pin_song(&self, song_id: &str, name: &str, cover_art_id: &str) -> StoreResult<()> {
        self.pin(
            PinKind::Song,
            song_id,
            name,
            cover_art_id,
            &[song_id.to_owned()],
        )
    }

    /// Replace the member songs of an existing pin.
    pub fn set_members(
        &self,
        kind: PinKind,
        item_id: &str,
        song_ids: &[String],
    ) -> StoreResult<()> {
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            let exists = conn
                .query_row(
                    "SELECT 1 FROM offline_pin WHERE kind = ?1 AND item_id = ?2",
                    params![kind as i32, item_id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !exists {
                return Err(invalid_argument("The pin does not exist."));
            }
            Self::replace_members(conn, kind, item_id, song_ids)
        })
    }

    /// Update the display name and cover art id of an existing pin.
    pub fn update_pin_info(
        &self,
        kind: PinKind,
        item_id: &str,
        name: &str,
        cover_art_id: &str,
    ) -> StoreResult<()> {
        let conn = self.conn()?;
        let changed = conn.execute(
            "UPDATE offline_pin SET name = ?1, cover_art_id = ?2 WHERE kind = ?3 AND item_id = ?4",
            params![name, cover_art_id, kind as i32, item_id],
        )?;
        if changed == 0 {
            return Err(invalid_argument("The pin does not exist."));
        }
        Ok(())
    }

    /// Remove a pin and its member rows. File records stay until [`Self::remove_file`].
    pub fn unpin(&self, kind: PinKind, item_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            conn.execute(
                "DELETE FROM offline_pin_member WHERE kind = ?1 AND item_id = ?2",
                params![kind as i32, item_id],
            )?;
            conn.execute(
                "DELETE FROM offline_pin WHERE kind = ?1 AND item_id = ?2",
                params![kind as i32, item_id],
            )?;
            Ok(())
        })
    }

    /// Return the summary of one pin, or `None` when absent.
    pub fn pin_by_id(&self, kind: PinKind, item_id: &str) -> StoreResult<Option<OfflinePin>> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT {PIN_COLUMNS} FROM {PIN_FROM} WHERE p.kind = ?1 AND p.item_id = ?2 GROUP BY p.kind, p.item_id"
        );
        conn.query_row(&sql, params![kind as i32, item_id], pin_from_row)
            .optional()
            .map_err(StoreError::from)
    }

    /// Return all pins sorted by case-insensitive name.
    pub fn pins(&self) -> StoreResult<Vec<OfflinePin>> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT {PIN_COLUMNS} FROM {PIN_FROM} GROUP BY p.kind, p.item_id \
             ORDER BY p.name COLLATE NOCASE, p.kind, p.item_id"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], pin_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(StoreError::from)
    }

    /// Return member song ids of a pin in member order.
    pub fn member_song_ids(&self, kind: PinKind, item_id: &str) -> StoreResult<Vec<String>> {
        self.string_column(
            "SELECT song_id FROM offline_pin_member WHERE kind = ?1 AND item_id = ?2 ORDER BY position",
            params![kind as i32, item_id],
        )
    }

    /// Return `true` when at least one pin requires `song_id`.
    pub fn is_needed(&self, song_id: &str) -> StoreResult<bool> {
        let conn = self.conn()?;
        let exists = conn
            .query_row(
                "SELECT 1 FROM offline_pin_member WHERE song_id = ?1 LIMIT 1",
                [song_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        Ok(exists)
    }

    /// Return sorted distinct song ids needed by any pin.
    pub fn needed_song_ids(&self) -> StoreResult<Vec<String>> {
        self.string_column(
            "SELECT DISTINCT song_id FROM offline_pin_member ORDER BY song_id",
            [],
        )
    }

    /// Return the state of each needed song keyed by song id.
    pub fn needed_songs(&self) -> StoreResult<HashMap<String, NeededSong>> {
        let conn = self.conn()?;
        let sql =
            format!("SELECT song_id, state, path <> '', error FROM offline_file WHERE {IS_MEMBER}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            Ok((
                text_col(row, 0)?,
                NeededSong {
                    state: FileState::from_i32(row.get(1)?),
                    has_file: row.get::<_, i32>(2)? != 0,
                    error: OfflineError::from_key(&text_col(row, 3)?),
                },
            ))
        })?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(StoreError::from)
    }

    /// Return sorted distinct cover art ids needed by pinned songs, albums, and pins.
    pub fn needed_cover_art_ids(&self) -> StoreResult<Vec<String>> {
        self.string_column(
            "SELECT cover FROM (\
             SELECT CASE WHEN cover_art_id <> '' THEN cover_art_id WHEN album_id <> '' THEN album_id ELSE id END AS cover FROM song \
             WHERE id IN (SELECT song_id FROM offline_pin_member) \
             UNION SELECT cover_art_id FROM offline_pin \
             UNION SELECT a.cover_art_id FROM album a JOIN offline_pin p ON p.kind = 1 AND p.item_id = a.id) \
             WHERE cover <> '' ORDER BY cover",
            [],
        )
    }

    /// Return the file record for `song_id`, if present.
    pub fn file(&self, song_id: &str) -> StoreResult<Option<OfflineFile>> {
        let list = self.files_where("song_id = ?1", [song_id], "")?;
        Ok(list.into_iter().next())
    }

    /// Return the file record for `song_id` only when needed and complete on disk.
    pub fn playable_file(&self, song_id: &str) -> StoreResult<Option<OfflineFile>> {
        let where_clause = format!("song_id = ?1 AND path <> '' AND {IS_MEMBER}");
        let list = self.files_where(&where_clause, [song_id], "")?;
        Ok(list.into_iter().next())
    }

    /// Return sorted song ids that are needed and have a complete file.
    pub fn playable_song_ids(&self) -> StoreResult<Vec<String>> {
        let sql = format!(
            "SELECT song_id FROM offline_file WHERE path <> '' AND {IS_MEMBER} ORDER BY song_id"
        );
        self.string_column(&sql, [])
    }

    /// Return relative paths of all playable songs keyed by song id.
    pub fn playable_paths(&self) -> StoreResult<HashMap<String, String>> {
        let conn = self.conn()?;
        let sql =
            format!("SELECT song_id, path FROM offline_file WHERE path <> '' AND {IS_MEMBER}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| Ok((text_col(row, 0)?, text_col(row, 1)?)))?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(StoreError::from)
    }

    /// Return all non-empty relative paths recorded in `offline_file`.
    pub fn known_paths(&self) -> StoreResult<HashSet<String>> {
        let paths = self.string_column("SELECT path FROM offline_file WHERE path <> ''", [])?;
        Ok(paths.into_iter().collect())
    }

    /// Return up to `limit` needed queued files that are not missing on the server.
    pub fn files_to_download(&self, limit: i32) -> StoreResult<Vec<OfflineFile>> {
        let where_clause = format!("state = 0 AND remote <> 2 AND {IS_MEMBER}");
        let tail = format!("ORDER BY requested_at, rowid LIMIT {}", limit.max(0));
        self.files_where(&where_clause, [], &tail)
    }

    /// Return file records that no pin needs any longer.
    pub fn files_to_remove(&self) -> StoreResult<Vec<OfflineFile>> {
        let where_clause = format!("NOT ({IS_MEMBER})");
        self.files_where(&where_clause, [], "ORDER BY song_id")
    }

    /// Return summary counts and byte sizes of needed offline files.
    pub fn file_counts(&self) -> StoreResult<OfflineFileCounts> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT COALESCE(SUM(f.state = 0), 0), COALESCE(SUM(f.state = 1), 0), \
             COALESCE(SUM(f.state = 2), 0), COALESCE(SUM(f.state = 3), 0), \
             COALESCE(SUM(CASE WHEN f.path <> '' THEN f.size ELSE 0 END), 0), \
             COALESCE(SUM(CASE WHEN f.path = '' AND f.state <> 2 THEN COALESCE(s.size, 0) ELSE 0 END), 0) \
             FROM offline_file f LEFT JOIN song s ON s.id = f.song_id WHERE f.{IS_MEMBER}"
        );
        conn.query_row(&sql, [], |row| {
            Ok(OfflineFileCounts {
                queued: row.get(0)?,
                downloading: row.get(1)?,
                ready: row.get(2)?,
                failed: row.get(3)?,
                ready_bytes: row.get(4)?,
                pending_bytes: row.get(5)?,
            })
        })
        .map_err(StoreError::from)
    }

    /// Mark `song_id` as downloading, clearing previous error and byte progress.
    pub fn mark_downloading(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 1, bytes_done = 0, error = '' WHERE song_id = ?1",
            [song_id],
        )?;
        Ok(())
    }

    /// Store the `Last-Modified` validator of an in-progress `.part` file.
    pub fn set_part_validator(&self, song_id: &str, validator: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET part_validator = ?1 WHERE song_id = ?2",
            params![validator, song_id],
        )?;
        Ok(())
    }

    /// Return a `Downloading` record back to `Queued` while keeping its `.part` validator.
    pub fn requeue(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 0 WHERE song_id = ?1 AND state = 1",
            [song_id],
        )?;
        Ok(())
    }

    /// Update `bytes_done` when `song_id` is in `Downloading` state.
    pub fn set_progress(&self, song_id: &str, bytes_done: i64) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET bytes_done = ?1 WHERE song_id = ?2 AND state = 1",
            params![bytes_done, song_id],
        )?;
        Ok(())
    }

    /// Mark `song_id` as `Failed` with `error`. Any existing complete file remains playable.
    pub fn mark_failed(&self, song_id: &str, error: OfflineError) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 3, error = ?1 WHERE song_id = ?2",
            params![error.key(), song_id],
        )?;
        Ok(())
    }

    /// Record a finished download and return any replaced previous relative path.
    pub fn record_finished(&self, file: &FinishedFile) -> StoreResult<String> {
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            let previous: Option<String> = conn
                .query_row(
                    "SELECT path FROM offline_file WHERE song_id = ?1",
                    [&file.song_id],
                    |row| text_col(row, 0),
                )
                .optional()?;
            let Some(previous) = previous else {
                return Err(invalid_argument("The song has no record."));
            };
            let replaced = if previous != file.path {
                previous
            } else {
                String::new()
            };
            conn.execute(
                "UPDATE offline_file SET state = 2, remote = CASE WHEN remote = 1 THEN 0 ELSE remote END, \
                 path = ?1, size = ?2, suffix = ?3, content_type = ?4, quality = ?5, server_size = ?6, \
                 server_suffix = ?7, server_marker = ?8, bytes_done = ?9, finished_at = ?10, \
                 error = '', part_validator = '' WHERE song_id = ?11",
                params![
                    file.path,
                    file.size,
                    file.suffix,
                    file.content_type,
                    file.quality,
                    file.server.size,
                    file.server.suffix,
                    file.server.marker,
                    file.size,
                    system_now_ms(),
                    file.song_id,
                ],
            )?;
            Ok(replaced)
        })
    }

    /// Clear a missing file's path and requeue it for download.
    pub fn mark_file_lost(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 0, path = '', size = 0, suffix = '', content_type = '', \
             quality = '', bytes_done = 0, error = '', part_validator = '', requested_at = ?1 \
             WHERE song_id = ?2 AND path <> ''",
            params![system_now_ms(), song_id],
        )?;
        Ok(())
    }

    /// Mark an existing current file as changed on the server and queue it again.
    pub fn mark_changed(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET remote = 1, state = 0, bytes_done = 0, part_validator = '' \
             WHERE song_id = ?1 AND path <> '' AND remote = 0",
            [song_id],
        )?;
        Ok(())
    }

    /// Mark a song as missing on the server.
    pub fn mark_missing(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET remote = 2 WHERE song_id = ?1",
            [song_id],
        )?;
        Ok(())
    }

    /// Mark a previously missing song as present again (`Current`).
    pub fn mark_present(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET remote = 0 WHERE song_id = ?1 AND remote = 2",
            [song_id],
        )?;
        Ok(())
    }

    /// Reset any interrupted `Downloading` records back to `Queued`.
    pub fn reset_interrupted(&self) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 0, bytes_done = 0 WHERE state = 1",
            [],
        )?;
        Ok(())
    }

    /// Requeue all `Failed` records.
    pub fn retry_failed(&self) -> StoreResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE offline_file SET state = 0, bytes_done = 0, error = '' WHERE state = 3",
            [],
        )?;
        Ok(())
    }

    /// Requeue ready or failed non-missing files whose stored quality differs from `quality_key`.
    pub fn requeue_for_quality(&self, quality_key: &str) -> StoreResult<i32> {
        let conn = self.conn()?;
        let changed = conn.execute(
            "UPDATE offline_file SET state = 0, bytes_done = 0 \
             WHERE path <> '' AND quality <> ?1 AND remote <> 2 AND state IN (2, 3)",
            [quality_key],
        )?;
        Ok(changed as i32)
    }

    /// Remove the file record and lyrics of an unneeded song.
    pub fn remove_file(&self, song_id: &str) -> StoreResult<()> {
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            if self.is_needed(song_id)? {
                return Err(invalid_argument("The song is still needed by a pin."));
            }
            conn.execute("DELETE FROM offline_file WHERE song_id = ?1", [song_id])?;
            conn.execute("DELETE FROM offline_lyrics WHERE song_id = ?1", [song_id])?;
            Ok(())
        })
    }

    /// Store cached lyrics (or a negative `"not found"` marker when `lyrics` is `None`) for a needed song.
    pub fn set_lyrics(
        &self,
        song_id: &str,
        lyrics: Option<&StructuredLyrics>,
        source: &str,
    ) -> StoreResult<()> {
        let conn = self.conn()?;
        with_savepoint(conn, "offline_store", || {
            if !self.is_needed(song_id)? {
                return Err(invalid_argument("The song is not needed by a pin."));
            }
            let mut lines_json = Vec::new();
            if let Some(lyrics) = lyrics {
                for line in &lyrics.lines {
                    let mut row = vec![Value::from(line.start_ms), Value::from(line.text.as_str())];
                    if !line.cues.is_empty() {
                        let cues: Vec<Value> = line
                            .cues
                            .iter()
                            .map(|cue| {
                                Value::Array(vec![
                                    Value::from(cue.start_ms),
                                    Value::from(cue.end_ms),
                                    Value::from(cue.text.as_str()),
                                ])
                            })
                            .collect();
                        row.push(Value::Array(cues));
                    }
                    lines_json.push(Value::Array(row));
                }
            }
            let lines_text = serde_json::to_string(&Value::Array(lines_json))
                .unwrap_or_else(|_| "[]".to_owned());
            let found = i32::from(lyrics.is_some());
            let synced = i32::from(lyrics.is_some_and(|l| l.synced));
            let language = lyrics.map(|l| l.language.as_str()).unwrap_or("");
            conn.execute(
                "INSERT INTO offline_lyrics(song_id, found, source, synced, language, lines) VALUES(?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(song_id) DO UPDATE SET found = excluded.found, source = excluded.source, synced = excluded.synced, \
                 language = excluded.language, lines = excluded.lines",
                params![song_id, found, source, synced, language, lines_text],
            )?;
            Ok(())
        })
    }

    /// Read cached lyrics for `song_id`, if present.
    pub fn lyrics(&self, song_id: &str) -> StoreResult<Option<OfflineLyrics>> {
        let conn = self.conn()?;
        let row = conn
            .query_row(
                "SELECT found, source, synced, language, lines FROM offline_lyrics WHERE song_id = ?1",
                [song_id],
                |row| {
                    Ok((
                        row.get::<_, i32>(0)? != 0,
                        text_col(row, 1)?,
                        row.get::<_, i32>(2)? != 0,
                        text_col(row, 3)?,
                        text_col(row, 4)?,
                    ))
                },
            )
            .optional()?;
        let Some((found, source, synced, language, lines_raw)) = row else {
            return Ok(None);
        };
        let mut lines = Vec::new();
        if let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(&lines_raw) {
            for entry in entries {
                let Some(row) = entry.as_array() else {
                    continue;
                };
                if row.len() < 2 {
                    continue;
                }
                let start_ms = row[0].as_i64().unwrap_or(0);
                let text = row[1].as_str().unwrap_or_default().to_owned();
                let mut cues = Vec::new();
                if let Some(cue_array) = row.get(2).and_then(Value::as_array) {
                    cues.reserve(cue_array.len());
                    for cue_val in cue_array {
                        if let Some(parts) = cue_val.as_array()
                            && parts.len() >= 3
                        {
                            cues.push(LyricCue {
                                start_ms: parts[0].as_i64().unwrap_or(0),
                                end_ms: parts[1].as_i64().unwrap_or(0),
                                text: parts[2].as_str().unwrap_or_default().to_owned(),
                            });
                        }
                    }
                }
                lines.push(LyricLine {
                    start_ms,
                    text,
                    cues,
                });
            }
        }
        Ok(Some(OfflineLyrics {
            found,
            source,
            lyrics: StructuredLyrics {
                synced,
                offset_ms: 0,
                language,
                kind: String::new(),
                lines,
            },
        }))
    }

    /// Return song ids of needed songs that have a cached lyrics record.
    pub fn songs_with_lyrics(&self) -> StoreResult<HashSet<String>> {
        let sql = format!("SELECT song_id FROM offline_lyrics WHERE {IS_MEMBER}");
        let ids = self.string_column(&sql, [])?;
        Ok(ids.into_iter().collect())
    }

    /// Return sorted song ids of needed songs that have no cached lyrics record yet.
    pub fn songs_without_lyrics(&self) -> StoreResult<Vec<String>> {
        self.string_column(
            "SELECT DISTINCT song_id FROM offline_pin_member \
             WHERE song_id NOT IN (SELECT song_id FROM offline_lyrics) ORDER BY song_id",
            [],
        )
    }
}
