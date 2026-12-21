// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite cache of one server library.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use flutterplay_types::{Album, Artist, Genre, ItemKind, Playlist, Song, StarredItems};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params, params_from_iter};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{LIBRARY_MIGRATIONS, open_sqlite};
use crate::query::{LibraryEntity, LibraryQuery};
use crate::sort::{SortSpec, section_of, sort_field, sort_text};

const ARTIST_COLUMNS: &str = "id, name, sort_name, album_count, cover_art_id, starred_at, rating";
const ALBUM_COLUMNS: &str = "id, name, sort_name, artist_id, artist_name, year, genre, song_count, duration_ms, cover_art_id, created_at, starred_at, rating";
const SONG_COLUMNS: &str = "id, album_id, album_name, artist_id, artist_name, title, track_no, disc_no, duration_ms, year, genre, suffix, bitrate, size, path, cover_art_id, starred_at, rating, play_count, rg_track_gain, rg_album_gain, rg_track_peak, rg_album_peak, updated_at";
const GENRE_COLUMNS: &str = "name, song_count, album_count";
const PLAYLIST_COLUMNS: &str = "id, name, owner, public, song_count, duration_ms, updated_at, cover_art_id, is_smart, comment, rules_json";

/// Ids of songs that are ready offline. The file is on disk, and a pin needs the song.
const READY_SONGS: &str = "(SELECT song_id FROM offline_file WHERE path <> '' AND song_id IN (SELECT song_id FROM offline_pin_member))";

const CHUNK_SIZE: usize = 500;

/// One row returned from `LibraryStore::fetch`.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryItem {
    Album(Album),
    Artist(Artist),
    Song(Song),
    Genre(Genre),
    Playlist(Playlist),
}

/// The start of a section of a list sorted by name: the letter and the offset of its first row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub letter: String,
    pub offset: i32,
}

/// Every order by name starts with the column `sort_key`. The other orders start with another column or with a sub-query.
const NAME_ORDER_PREFIX: &str = "sort_key";

/// The text that orders an album or an artist: the sort name when the server has one, else the name.
pub fn sort_key(sort_name: &str, name: &str) -> String {
    sort_text(if sort_name.is_empty() {
        name
    } else {
        sort_name
    })
}

fn name_key(name: &str) -> String {
    sort_text(name)
}

fn direction(sort: &SortSpec) -> &'static str {
    if sort.descending { " DESC" } else { " ASC" }
}

fn plays_of(song_column: &str, owner: &str) -> String {
    format!("(SELECT COALESCE(SUM(play_count), 0) FROM song WHERE song.{song_column} = {owner}.id)")
}

fn album_order(sort: &SortSpec) -> String {
    let d = direction(sort);
    match sort.field.as_str() {
        sort_field::ARTIST => format!("artist_key{d}, (year = 0), year, sort_key, id"),
        sort_field::YEAR => format!("(year = 0), year{d}, sort_key, id"),
        sort_field::ADDED => format!("(created_at = ''), created_at{d}, sort_key, id"),
        sort_field::PLAYS => format!("{}{d}, sort_key, id", plays_of("album_id", "album")),
        sort_field::RATING => format!("rating{d}, sort_key, id"),
        _ => format!("sort_key{d}, id"),
    }
}

fn artist_order(sort: &SortSpec) -> String {
    let d = direction(sort);
    match sort.field.as_str() {
        sort_field::ALBUMS => format!("album_count{d}, sort_key, id"),
        sort_field::PLAYS => format!("{}{d}, sort_key, id", plays_of("artist_id", "artist")),
        sort_field::RATING => format!("rating{d}, sort_key, id"),
        _ => format!("sort_key{d}, id"),
    }
}

fn playlist_order(sort: &SortSpec) -> String {
    let d = direction(sort);
    match sort.field.as_str() {
        sort_field::SONGS => format!("song_count{d}, sort_key, id"),
        sort_field::DURATION => format!("duration_ms{d}, sort_key, id"),
        sort_field::CHANGED => format!("(updated_at = ''), updated_at{d}, sort_key, id"),
        _ => format!("sort_key{d}, id"),
    }
}

fn song_order(query: &LibraryQuery) -> String {
    let sort = &query.sort;
    let d = direction(sort);
    // The date of a song is the date of its album.
    let added = "COALESCE((SELECT created_at FROM album WHERE album.id = song.album_id), '')";
    let in_playlist = !query.playlist_id.is_empty();
    let in_album = !query.album_id.is_empty();

    match sort.field.as_str() {
        sort_field::RANDOM => "RANDOM()".to_owned(),
        sort_field::ARTIST => {
            format!("artist_key{d}, album_key, album_id, disc_no, track_no, sort_key, id")
        }
        sort_field::ALBUM => format!("album_key{d}, album_id, disc_no, track_no, id"),
        sort_field::YEAR => format!("(year = 0), year{d}, sort_key, id"),
        sort_field::DURATION => format!("duration_ms{d}, sort_key, id"),
        sort_field::ADDED => format!("({added} = ''), {added}{d}, album_id, disc_no, track_no, id"),
        sort_field::PLAYS => format!("play_count{d}, sort_key, id"),
        sort_field::RATING => format!("rating{d}, sort_key, id"),
        sort_field::TITLE => format!("sort_key{d}, id"),
        _ if in_playlist => format!("playlist_song.position{d}"),
        _ if in_album => format!("disc_no{d}, track_no{d}, id"),
        _ => format!("sort_key{d}, id"),
    }
}

fn nullable_double(value: f64) -> Option<f64> {
    if value.is_nan() { None } else { Some(value) }
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

fn double_or_nan(row: &Row<'_>, index: usize) -> rusqlite::Result<f64> {
    Ok(row.get::<_, Option<f64>>(index)?.unwrap_or(f64::NAN))
}

fn artist_from_row(row: &Row<'_>) -> rusqlite::Result<Artist> {
    Ok(Artist {
        id: text_col(row, 0)?,
        name: text_col(row, 1)?,
        sort_name: text_col(row, 2)?,
        album_count: row.get(3)?,
        cover_art_id: text_col(row, 4)?,
        starred_at: text_col(row, 5)?,
        rating: row.get(6)?,
    })
}

fn album_from_row(row: &Row<'_>) -> rusqlite::Result<Album> {
    Ok(Album {
        id: text_col(row, 0)?,
        name: text_col(row, 1)?,
        sort_name: text_col(row, 2)?,
        artist_id: text_col(row, 3)?,
        artist_name: text_col(row, 4)?,
        year: row.get(5)?,
        genre: text_col(row, 6)?,
        song_count: row.get(7)?,
        duration_ms: row.get(8)?,
        cover_art_id: text_col(row, 9)?,
        created_at: text_col(row, 10)?,
        starred_at: text_col(row, 11)?,
        rating: row.get(12)?,
    })
}

fn song_from_row(row: &Row<'_>) -> rusqlite::Result<Song> {
    Ok(Song {
        id: text_col(row, 0)?,
        album_id: text_col(row, 1)?,
        album_name: text_col(row, 2)?,
        artist_id: text_col(row, 3)?,
        artist_name: text_col(row, 4)?,
        title: text_col(row, 5)?,
        track_number: row.get(6)?,
        disc_number: row.get(7)?,
        duration_ms: row.get(8)?,
        year: row.get(9)?,
        genre: text_col(row, 10)?,
        suffix: text_col(row, 11)?,
        bit_rate: row.get(12)?,
        size: row.get(13)?,
        path: text_col(row, 14)?,
        cover_art_id: text_col(row, 15)?,
        starred_at: text_col(row, 16)?,
        rating: row.get(17)?,
        play_count: row.get(18)?,
        replay_gain_track_gain: double_or_nan(row, 19)?,
        replay_gain_album_gain: double_or_nan(row, 20)?,
        replay_gain_track_peak: double_or_nan(row, 21)?,
        replay_gain_album_peak: double_or_nan(row, 22)?,
        updated_at: text_col(row, 23)?,
        ..Song::default()
    })
}

fn genre_from_row(row: &Row<'_>) -> rusqlite::Result<Genre> {
    Ok(Genre {
        name: text_col(row, 0)?,
        song_count: row.get(1)?,
        album_count: row.get(2)?,
    })
}

fn playlist_from_row(row: &Row<'_>) -> rusqlite::Result<Playlist> {
    let public_int: i32 = row.get(3)?;
    let smart_int: i32 = row.get(8)?;
    Ok(Playlist {
        id: text_col(row, 0)?,
        name: text_col(row, 1)?,
        owner: text_col(row, 2)?,
        is_public: public_int != 0,
        song_count: row.get(4)?,
        duration_ms: row.get(5)?,
        updated_at: text_col(row, 6)?,
        cover_art_id: text_col(row, 7)?,
        is_smart: smart_int != 0,
        comment: text_col(row, 9)?,
        rules_json: text_col(row, 10)?,
    })
}

fn like_pattern(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 2);
    escaped.push('%');
    for ch in text.chars() {
        match ch {
            '\\' | '%' | '_' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
    }
    escaped.push('%');
    escaped
}

struct SelectParts {
    columns: String,
    from: String,
    where_clauses: Vec<String>,
    binds: Vec<Value>,
    order_by: String,
}

fn add_filter(parts: &mut SelectParts, column: &str, value: &str) {
    if !value.is_empty() {
        parts.where_clauses.push(format!("{column} = ?"));
        parts.binds.push(Value::Text(value.to_owned()));
    }
}

fn add_genre_filter(parts: &mut SelectParts, value: &str) {
    if !value.is_empty() {
        parts
            .where_clauses
            .push("genre = ? COLLATE NOCASE".to_owned());
        parts.binds.push(Value::Text(value.to_owned()));
    }
}

fn add_text_filter(parts: &mut SelectParts, text: &str, columns: &[&str]) {
    if text.is_empty() {
        return;
    }
    let pattern = like_pattern(text);
    let mut conditions = Vec::with_capacity(columns.len());
    for column in columns {
        conditions.push(format!("{column} LIKE ? ESCAPE '\\'"));
        parts.binds.push(Value::Text(pattern.clone()));
    }
    parts
        .where_clauses
        .push(format!("({})", conditions.join(" OR ")));
}

fn select_parts(query: &LibraryQuery) -> SelectParts {
    let mut parts = SelectParts {
        columns: String::new(),
        from: String::new(),
        where_clauses: Vec::new(),
        binds: Vec::new(),
        order_by: String::new(),
    };

    match query.entity {
        LibraryEntity::Album => {
            parts.columns = ALBUM_COLUMNS.to_owned();
            parts.from = "album".to_owned();
            add_filter(&mut parts, "artist_id", &query.artist_id);
            add_genre_filter(&mut parts, &query.genre);
            if query.starred_only {
                parts.where_clauses.push("starred_at <> ''".to_owned());
            }
            add_text_filter(&mut parts, &query.text, &["name", "artist_name"]);
            if query.playable_only {
                parts.where_clauses.push(format!(
                    "EXISTS (SELECT 1 FROM song WHERE song.album_id = album.id AND song.id IN {READY_SONGS})"
                ));
                parts.columns = parts
                    .columns
                    .replace(
                        " song_count,",
                        &format!(
                            " (SELECT COUNT(*) FROM song WHERE song.album_id = album.id AND song.id IN {READY_SONGS}) AS song_count,"
                        ),
                    )
                    .replace(
                        " duration_ms,",
                        &format!(
                            " (SELECT COALESCE(SUM(duration_ms), 0) FROM song WHERE song.album_id = album.id AND song.id IN {READY_SONGS}) AS duration_ms,"
                        ),
                    );
            }
            parts.order_by = album_order(&query.sort);
        }
        LibraryEntity::Artist => {
            parts.columns = ARTIST_COLUMNS.to_owned();
            parts.from = "artist".to_owned();
            add_filter(&mut parts, "id", &query.artist_id);
            if query.starred_only {
                parts.where_clauses.push("starred_at <> ''".to_owned());
            }
            add_text_filter(&mut parts, &query.text, &["name"]);
            if query.playable_only {
                let albums = format!(
                    "SELECT 1 FROM album WHERE album.artist_id = artist.id AND EXISTS (SELECT 1 FROM song WHERE song.album_id = album.id AND song.id IN {READY_SONGS})"
                );
                parts.where_clauses.push(format!(
                    "(EXISTS (SELECT 1 FROM song WHERE song.artist_id = artist.id AND song.id IN {READY_SONGS}) OR EXISTS ({albums}))"
                ));
                parts.columns = parts.columns.replace(
                    " album_count,",
                    &format!(" (SELECT COUNT(*) FROM ({albums})) AS album_count,"),
                );
            }
            parts.order_by = artist_order(&query.sort);
        }
        LibraryEntity::Song => {
            parts.columns = SONG_COLUMNS.to_owned();
            parts.from = "song".to_owned();
            add_filter(&mut parts, "album_id", &query.album_id);
            add_filter(&mut parts, "artist_id", &query.artist_id);
            add_genre_filter(&mut parts, &query.genre);
            if query.starred_only {
                parts.where_clauses.push("starred_at <> ''".to_owned());
            }
            add_text_filter(
                &mut parts,
                &query.text,
                &["title", "artist_name", "album_name"],
            );
            if query.playable_only {
                parts
                    .where_clauses
                    .push(format!("song.id IN {READY_SONGS}"));
            }
            if !query.playlist_id.is_empty() {
                parts.from =
                    "playlist_song JOIN song ON song.id = playlist_song.song_id".to_owned();
                add_filter(&mut parts, "playlist_song.playlist_id", &query.playlist_id);
            }
            parts.order_by = song_order(query);
        }
        LibraryEntity::Genre => {
            parts.columns = GENRE_COLUMNS.to_owned();
            parts.from = "genre".to_owned();
            add_text_filter(&mut parts, &query.text, &["name"]);
            if query.playable_only {
                let songs = format!(
                    "FROM song WHERE song.genre = genre.name COLLATE NOCASE AND song.id IN {READY_SONGS}"
                );
                parts
                    .where_clauses
                    .push(format!("EXISTS (SELECT 1 {songs})"));
                parts.columns = parts
                    .columns
                    .replace(
                        " song_count,",
                        &format!(" (SELECT COUNT(*) {songs}) AS song_count,"),
                    )
                    .replace(
                        " album_count",
                        &format!(" (SELECT COUNT(DISTINCT song.album_id) {songs}) AS album_count"),
                    );
            }
            parts.order_by = "sort_key, name".to_owned();
        }
        LibraryEntity::Playlist => {
            parts.columns = PLAYLIST_COLUMNS.to_owned();
            parts.from = "playlist".to_owned();
            if !query.playlist_owner.is_empty() {
                if query.shared_playlists_only {
                    parts
                        .where_clauses
                        .push("owner <> '' AND owner <> ?".to_owned());
                } else {
                    parts
                        .where_clauses
                        .push("(owner = ? OR owner = '')".to_owned());
                }
                parts.binds.push(Value::Text(query.playlist_owner.clone()));
            }
            add_text_filter(&mut parts, &query.text, &["name"]);
            if query.playable_only {
                let entries = format!(
                    "FROM playlist_song WHERE playlist_song.playlist_id = playlist.id AND playlist_song.song_id IN {READY_SONGS}"
                );
                parts
                    .where_clauses
                    .push(format!("EXISTS (SELECT 1 {entries})"));
                parts.columns = parts
                    .columns
                    .replace(
                        " song_count,",
                        &format!(" (SELECT COUNT(*) {entries}) AS song_count,"),
                    )
                    .replace(
                        " duration_ms,",
                        &format!(
                            " (SELECT COALESCE(SUM(song.duration_ms), 0) FROM playlist_song JOIN song ON song.id = playlist_song.song_id WHERE playlist_song.playlist_id = playlist.id AND song.id IN {READY_SONGS}) AS duration_ms,"
                        ),
                    );
            }
            parts.order_by = playlist_order(&query.sort);
        }
    }
    parts
}

fn where_clause(parts: &SelectParts) -> String {
    if parts.where_clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", parts.where_clauses.join(" AND "))
    }
}

fn table_of(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Song => "song",
        ItemKind::Album => "album",
        ItemKind::Artist => "artist",
    }
}

/// SQLite cache of one server library.
/// This type is not thread safe. Use it on one thread only.
#[derive(Debug, Default)]
pub struct LibraryStore {
    conn: Option<Connection>,
    last_error: String,
}

impl LibraryStore {
    /// Create a closed library store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the open SQLite connection for stores that share this database file.
    pub fn connection(&self) -> StoreResult<&Connection> {
        self.conn.as_ref().ok_or(StoreError::NotOpen)
    }

    fn conn_mut(&mut self) -> StoreResult<&mut Connection> {
        self.conn.as_mut().ok_or(StoreError::NotOpen)
    }

    fn fail<T>(&mut self, err: StoreError) -> StoreResult<T> {
        self.last_error = err.to_string();
        Err(err)
    }

    /// Open or create the database file. Apply the migrations. Rebuild the sort keys when needed.
    /// Pass `":memory:"` to open a database in memory.
    pub fn open(&mut self, path: impl AsRef<Path>) -> StoreResult<()> {
        self.close();
        self.last_error.clear();
        let conn = match open_sqlite(path, LIBRARY_MIGRATIONS) {
            Ok(conn) => conn,
            Err(err) => return self.fail(err),
        };
        self.conn = Some(conn);
        if let Err(err) = self.rebuild_sort_keys() {
            self.close();
            return self.fail(err);
        }
        Ok(())
    }

    /// Open an existing database file for reading only.
    /// Do not apply a migration. Do not write anything.
    /// Another connection (the writer of the file) keeps the schema and the sort keys.
    /// The connection waits up to 5 seconds for a lock.
    pub fn open_read_only(&mut self, path: impl AsRef<Path>) -> StoreResult<()> {
        self.close();
        self.last_error.clear();
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        match Connection::open_with_flags(path, flags) {
            Ok(conn) => {
                conn.pragma_update(None, "cache_size", -512)?;
                conn.pragma_update(None, "mmap_size", 0)?;
                self.conn = Some(conn);
                Ok(())
            }
            Err(err) => self.fail(err.into()),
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

    fn rebuild_sort_keys(&mut self) -> StoreResult<()> {
        const VERSION: &str = "2";
        const STATE_KEY: &str = "sort_key_version";
        const BATCH_SIZE: usize = 500;

        if self.sync_state(STATE_KEY)? == VERSION {
            return Ok(());
        }

        let conn = self.conn_mut()?;
        let tx = conn.transaction()?;

        // Album
        {
            let mut last_id: Option<String> = None;
            loop {
                let batch = {
                    let mut stmt = match last_id.as_deref() {
                        None => tx.prepare_cached(
                            "SELECT id, name, sort_name, artist_name FROM album ORDER BY id LIMIT ?1",
                        )?,
                        Some(_) => tx.prepare_cached(
                            "SELECT id, name, sort_name, artist_name FROM album WHERE id > ?1 ORDER BY id LIMIT ?2",
                        )?,
                    };
                    let map_row = |row: &rusqlite::Row<'_>| {
                        let id = text_col(row, 0)?;
                        let name = text_col(row, 1)?;
                        let sort_name = text_col(row, 2)?;
                        let artist_name = text_col(row, 3)?;
                        Ok((sort_key(&sort_name, &name), name_key(&artist_name), id))
                    };
                    match last_id.as_deref() {
                        None => stmt
                            .query_map(params![BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                        Some(cursor) => stmt
                            .query_map(params![cursor, BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                    }
                };
                if batch.is_empty() {
                    break;
                }
                let mut update = tx.prepare_cached(
                    "UPDATE album SET sort_key = ?1, artist_key = ?2 WHERE id = ?3",
                )?;
                for (sk, ak, id) in &batch {
                    update.execute(params![sk, ak, id])?;
                }
                if batch.len() < BATCH_SIZE {
                    break;
                }
                last_id = batch.last().map(|(_, _, id)| id.clone());
            }
        }

        // Artist
        {
            let mut last_id: Option<String> = None;
            loop {
                let batch = {
                    let mut stmt = match last_id.as_deref() {
                        None => tx.prepare_cached(
                            "SELECT id, name, sort_name FROM artist ORDER BY id LIMIT ?1",
                        )?,
                        Some(_) => tx.prepare_cached(
                            "SELECT id, name, sort_name FROM artist WHERE id > ?1 ORDER BY id LIMIT ?2",
                        )?,
                    };
                    let map_row = |row: &rusqlite::Row<'_>| {
                        let id = text_col(row, 0)?;
                        let name = text_col(row, 1)?;
                        let sort_name = text_col(row, 2)?;
                        Ok((sort_key(&sort_name, &name), id))
                    };
                    match last_id.as_deref() {
                        None => stmt
                            .query_map(params![BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                        Some(cursor) => stmt
                            .query_map(params![cursor, BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                    }
                };
                if batch.is_empty() {
                    break;
                }
                let mut update =
                    tx.prepare_cached("UPDATE artist SET sort_key = ?1 WHERE id = ?2")?;
                for (sk, id) in &batch {
                    update.execute(params![sk, id])?;
                }
                if batch.len() < BATCH_SIZE {
                    break;
                }
                last_id = batch.last().map(|(_, id)| id.clone());
            }
        }

        // Song
        {
            let mut last_id: Option<String> = None;
            loop {
                let batch = {
                    let mut stmt = match last_id.as_deref() {
                        None => tx.prepare_cached(
                            "SELECT id, title, album_name, artist_name FROM song ORDER BY id LIMIT ?1",
                        )?,
                        Some(_) => tx.prepare_cached(
                            "SELECT id, title, album_name, artist_name FROM song WHERE id > ?1 ORDER BY id LIMIT ?2",
                        )?,
                    };
                    let map_row = |row: &rusqlite::Row<'_>| {
                        let id = text_col(row, 0)?;
                        let title = text_col(row, 1)?;
                        let album_name = text_col(row, 2)?;
                        let artist_name = text_col(row, 3)?;
                        Ok((
                            name_key(&title),
                            name_key(&album_name),
                            name_key(&artist_name),
                            id,
                        ))
                    };
                    match last_id.as_deref() {
                        None => stmt
                            .query_map(params![BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                        Some(cursor) => stmt
                            .query_map(params![cursor, BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                    }
                };
                if batch.is_empty() {
                    break;
                }
                let mut update = tx.prepare_cached(
                    "UPDATE song SET sort_key = ?1, album_key = ?2, artist_key = ?3 WHERE id = ?4",
                )?;
                for (sk, alk, ark, id) in &batch {
                    update.execute(params![sk, alk, ark, id])?;
                }
                if batch.len() < BATCH_SIZE {
                    break;
                }
                last_id = batch.last().map(|(_, _, _, id)| id.clone());
            }
        }

        // Genre
        {
            let mut last_name: Option<String> = None;
            loop {
                let batch = {
                    let mut stmt = match last_name.as_deref() {
                        None => {
                            tx.prepare_cached("SELECT name FROM genre ORDER BY name LIMIT ?1")?
                        }
                        Some(_) => tx.prepare_cached(
                            "SELECT name FROM genre WHERE name > ?1 ORDER BY name LIMIT ?2",
                        )?,
                    };
                    let map_row = |row: &rusqlite::Row<'_>| {
                        let name = text_col(row, 0)?;
                        Ok((name_key(&name), name))
                    };
                    match last_name.as_deref() {
                        None => stmt
                            .query_map(params![BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                        Some(cursor) => stmt
                            .query_map(params![cursor, BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                    }
                };
                if batch.is_empty() {
                    break;
                }
                let mut update =
                    tx.prepare_cached("UPDATE genre SET sort_key = ?1 WHERE name = ?2")?;
                for (sk, name) in &batch {
                    update.execute(params![sk, name])?;
                }
                if batch.len() < BATCH_SIZE {
                    break;
                }
                last_name = batch.last().map(|(_, name)| name.clone());
            }
        }

        // Playlist
        {
            let mut last_id: Option<String> = None;
            loop {
                let batch = {
                    let mut stmt = match last_id.as_deref() {
                        None => tx
                            .prepare_cached("SELECT id, name FROM playlist ORDER BY id LIMIT ?1")?,
                        Some(_) => tx.prepare_cached(
                            "SELECT id, name FROM playlist WHERE id > ?1 ORDER BY id LIMIT ?2",
                        )?,
                    };
                    let map_row = |row: &rusqlite::Row<'_>| {
                        let id = text_col(row, 0)?;
                        let name = text_col(row, 1)?;
                        Ok((name_key(&name), id))
                    };
                    match last_id.as_deref() {
                        None => stmt
                            .query_map(params![BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                        Some(cursor) => stmt
                            .query_map(params![cursor, BATCH_SIZE as i64], map_row)?
                            .collect::<rusqlite::Result<Vec<_>>>()?,
                    }
                };
                if batch.is_empty() {
                    break;
                }
                let mut update =
                    tx.prepare_cached("UPDATE playlist SET sort_key = ?1 WHERE id = ?2")?;
                for (sk, id) in &batch {
                    update.execute(params![sk, id])?;
                }
                if batch.len() < BATCH_SIZE {
                    break;
                }
                last_id = batch.last().map(|(_, id)| id.clone());
            }
        }

        tx.execute(
            "INSERT INTO sync_state(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![STATE_KEY, VERSION],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Read a value from `sync_state`. Return an empty string when the key is absent.
    pub fn sync_state(&self, key: &str) -> StoreResult<String> {
        let conn = self.connection()?;
        let value = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| text_col(row, 0),
            )
            .optional()?;
        Ok(value.unwrap_or_default())
    }

    /// Write a key and value into `sync_state`.
    pub fn set_sync_state(&mut self, key: &str, value: &str) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "INSERT INTO sync_state(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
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

    /// Raise the sync generation by one and return the new number.
    pub fn next_generation(&mut self) -> StoreResult<i32> {
        let current = match self.current_generation() {
            Ok(generation) => generation,
            Err(err) => return self.fail(err),
        };
        let next = current + 1;
        self.set_sync_state("generation", &next.to_string())?;
        Ok(next)
    }

    /// Return the number of the last sync that started, or 0 when no sync has started.
    pub fn current_generation(&self) -> StoreResult<i32> {
        let value = self.sync_state("generation")?;
        Ok(value.parse::<i32>().unwrap_or(0))
    }

    fn run_in_tx<F>(&mut self, body: F) -> StoreResult<()>
    where
        F: FnOnce(&rusqlite::Transaction<'_>) -> StoreResult<()>,
    {
        let result = (|| -> StoreResult<()> {
            let conn = self.conn_mut()?;
            let tx = conn.transaction()?;
            body(&tx)?;
            tx.commit()?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }

    /// Insert or update artists in one transaction.
    pub fn upsert_artists(&mut self, artists: &[Artist], generation: i32) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            let mut stmt = tx.prepare(
                "INSERT INTO artist(id, name, sort_name, sort_key, album_count, cover_art_id, starred_at, rating, seen) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_name = excluded.sort_name, sort_key = excluded.sort_key, \
                 album_count = excluded.album_count, cover_art_id = excluded.cover_art_id, starred_at = excluded.starred_at, \
                 rating = excluded.rating, seen = excluded.seen",
            )?;
            for artist in artists {
                stmt.execute(params![
                    artist.id,
                    artist.name,
                    artist.sort_name,
                    sort_key(&artist.sort_name, &artist.name),
                    artist.album_count,
                    artist.cover_art_id,
                    artist.starred_at,
                    artist.rating,
                    generation,
                ])?;
            }
            Ok(())
        })
    }

    /// Insert artists that the cache does not hold. Keep existing artist rows unchanged.
    pub fn insert_missing_artists(
        &mut self,
        artists: &[Artist],
        generation: i32,
    ) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO artist(id, name, sort_name, sort_key, album_count, cover_art_id, starred_at, rating, seen) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for artist in artists {
                stmt.execute(params![
                    artist.id,
                    artist.name,
                    artist.sort_name,
                    sort_key(&artist.sort_name, &artist.name),
                    artist.album_count,
                    artist.cover_art_id,
                    artist.starred_at,
                    artist.rating,
                    generation,
                ])?;
            }
            Ok(())
        })
    }

    /// Insert or update albums in one transaction.
    pub fn upsert_albums(&mut self, albums: &[Album], generation: i32) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            let mut stmt = tx.prepare(
                "INSERT INTO album(id, name, sort_name, sort_key, artist_id, artist_name, artist_key, year, genre, song_count, \
                 duration_ms, cover_art_id, created_at, starred_at, rating, seen) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16) \
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_name = excluded.sort_name, sort_key = excluded.sort_key, \
                 artist_id = excluded.artist_id, artist_name = excluded.artist_name, artist_key = excluded.artist_key, year = excluded.year, \
                 genre = excluded.genre, song_count = excluded.song_count, duration_ms = excluded.duration_ms, \
                 cover_art_id = excluded.cover_art_id, created_at = excluded.created_at, starred_at = excluded.starred_at, \
                 rating = excluded.rating, seen = excluded.seen",
            )?;
            for album in albums {
                stmt.execute(params![
                    album.id,
                    album.name,
                    album.sort_name,
                    sort_key(&album.sort_name, &album.name),
                    album.artist_id,
                    album.artist_name,
                    name_key(&album.artist_name),
                    album.year,
                    album.genre,
                    album.song_count,
                    album.duration_ms,
                    album.cover_art_id,
                    album.created_at,
                    album.starred_at,
                    album.rating,
                    generation,
                ])?;
            }
            Ok(())
        })
    }

    /// Insert or update songs in one transaction.
    pub fn upsert_songs(&mut self, songs: &[Song], generation: i32) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            let mut stmt = tx.prepare(
                "INSERT INTO song(id, album_id, album_name, album_key, artist_id, artist_name, artist_key, title, sort_key, \
                 track_no, disc_no, duration_ms, year, genre, suffix, bitrate, size, path, cover_art_id, starred_at, rating, \
                 play_count, rg_track_gain, rg_album_gain, rg_track_peak, rg_album_peak, updated_at, seen) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28) \
                 ON CONFLICT(id) DO UPDATE SET album_id = excluded.album_id, album_name = excluded.album_name, album_key = excluded.album_key, \
                 artist_id = excluded.artist_id, artist_name = excluded.artist_name, artist_key = excluded.artist_key, title = excluded.title, \
                 sort_key = excluded.sort_key, track_no = excluded.track_no, disc_no = excluded.disc_no, duration_ms = excluded.duration_ms, \
                 year = excluded.year, genre = excluded.genre, suffix = excluded.suffix, bitrate = excluded.bitrate, size = excluded.size, \
                 path = excluded.path, cover_art_id = excluded.cover_art_id, starred_at = excluded.starred_at, rating = excluded.rating, \
                 play_count = excluded.play_count, rg_track_gain = excluded.rg_track_gain, rg_album_gain = excluded.rg_album_gain, \
                 rg_track_peak = excluded.rg_track_peak, rg_album_peak = excluded.rg_album_peak, \
                 updated_at = CASE WHEN excluded.updated_at = '' THEN song.updated_at ELSE excluded.updated_at END, seen = excluded.seen",
            )?;
            for song in songs {
                stmt.execute(params![
                    song.id,
                    song.album_id,
                    song.album_name,
                    name_key(&song.album_name),
                    song.artist_id,
                    song.artist_name,
                    name_key(&song.artist_name),
                    song.title,
                    name_key(&song.title),
                    song.track_number,
                    song.disc_number,
                    song.duration_ms,
                    song.year,
                    song.genre,
                    song.suffix,
                    song.bit_rate,
                    song.size,
                    song.path,
                    song.cover_art_id,
                    song.starred_at,
                    song.rating,
                    song.play_count,
                    nullable_double(song.replay_gain_track_gain),
                    nullable_double(song.replay_gain_album_gain),
                    nullable_double(song.replay_gain_track_peak),
                    nullable_double(song.replay_gain_album_peak),
                    song.updated_at,
                    generation,
                ])?;
            }
            Ok(())
        })
    }

    /// Replace all genres in one transaction.
    pub fn replace_genres(&mut self, genres: &[Genre]) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            tx.execute("DELETE FROM genre", [])?;
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO genre(name, sort_key, song_count, album_count) VALUES(?1, ?2, ?3, ?4)",
            )?;
            for genre in genres {
                stmt.execute(params![
                    genre.name,
                    name_key(&genre.name),
                    genre.song_count,
                    genre.album_count,
                ])?;
            }
            Ok(())
        })
    }

    /// Store playlists and remove playlists that are not in the list.
    pub fn replace_playlists(&mut self, playlists: &[Playlist]) -> StoreResult<()> {
        let existing_ids = match self.playlist_ids() {
            Ok(ids) => ids,
            Err(err) => return self.fail(err),
        };
        let keep: HashSet<&str> = playlists.iter().map(|p| p.id.as_str()).collect();
        self.run_in_tx(|tx| {
            for id in &existing_ids {
                if !keep.contains(id.as_str()) {
                    tx.execute("DELETE FROM playlist WHERE id = ?1", [id])?;
                    tx.execute("DELETE FROM playlist_song WHERE playlist_id = ?1", [id])?;
                }
            }
            let mut stmt = tx.prepare(
                "INSERT INTO playlist(id, name, sort_key, owner, public, song_count, duration_ms, updated_at, cover_art_id, is_smart, comment, rules_json) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_key = excluded.sort_key, owner = excluded.owner, \
                 public = excluded.public, song_count = excluded.song_count, duration_ms = excluded.duration_ms, \
                 updated_at = excluded.updated_at, cover_art_id = excluded.cover_art_id, \
                 is_smart = excluded.is_smart, comment = excluded.comment, rules_json = excluded.rules_json",
            )?;
            for playlist in playlists {
                stmt.execute(params![
                    playlist.id,
                    playlist.name,
                    name_key(&playlist.name),
                    playlist.owner,
                    if playlist.is_public { 1i32 } else { 0i32 },
                    playlist.song_count,
                    playlist.duration_ms,
                    playlist.updated_at,
                    playlist.cover_art_id,
                    if playlist.is_smart { 1i32 } else { 0i32 },
                    playlist.comment,
                    playlist.rules_json,
                ])?;
            }
            Ok(())
        })
    }

    /// Insert or update one playlist without removing other playlists.
    pub fn upsert_playlist(&mut self, playlist: &Playlist) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "INSERT INTO playlist(id, name, sort_key, owner, public, song_count, duration_ms, updated_at, cover_art_id, is_smart, comment, rules_json) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_key = excluded.sort_key, owner = excluded.owner, \
                 public = excluded.public, song_count = excluded.song_count, duration_ms = excluded.duration_ms, \
                 updated_at = excluded.updated_at, cover_art_id = excluded.cover_art_id, \
                 is_smart = excluded.is_smart, comment = excluded.comment, rules_json = excluded.rules_json",
                params![
                    playlist.id,
                    playlist.name,
                    name_key(&playlist.name),
                    playlist.owner,
                    if playlist.is_public { 1i32 } else { 0i32 },
                    playlist.song_count,
                    playlist.duration_ms,
                    playlist.updated_at,
                    playlist.cover_art_id,
                    if playlist.is_smart { 1i32 } else { 0i32 },
                    playlist.comment,
                    playlist.rules_json,
                ],
            )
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

    /// Remove a playlist and its song list from the cache.
    pub fn delete_playlist(&mut self, playlist_id: &str) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            tx.execute(
                "DELETE FROM playlist_song WHERE playlist_id = ?1",
                [playlist_id],
            )?;
            tx.execute("DELETE FROM playlist WHERE id = ?1", [playlist_id])?;
            Ok(())
        })
    }

    /// Replace the songs of a playlist and update its cached counts.
    pub fn set_playlist_songs(
        &mut self,
        playlist_id: &str,
        song_ids: &[String],
    ) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            tx.execute(
                "DELETE FROM playlist_song WHERE playlist_id = ?1",
                [playlist_id],
            )?;
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO playlist_song(playlist_id, position, song_id) VALUES(?1, ?2, ?3)",
                )?;
                for (position, song_id) in song_ids.iter().enumerate() {
                    stmt.execute(params![playlist_id, position as i32, song_id])?;
                }
            }
            tx.execute(
                "UPDATE playlist SET song_count = ?1, duration_ms = COALESCE((\
                 SELECT SUM(song.duration_ms) FROM playlist_song JOIN song ON song.id = playlist_song.song_id WHERE playlist_song.playlist_id = ?2\
                 ), 0) WHERE id = ?3",
                params![song_ids.len() as i32, playlist_id, playlist_id],
            )?;
            Ok(())
        })
    }

    /// Mark exactly these items as starred and all other items as not starred.
    pub fn replace_starred(&mut self, starred: &StarredItems) -> StoreResult<()> {
        self.run_in_tx(|tx| {
            tx.execute("UPDATE artist SET starred_at = ''", [])?;
            {
                let mut stmt = tx.prepare("UPDATE artist SET starred_at = ?1 WHERE id = ?2")?;
                for item in &starred.artists {
                    let ts = if item.starred_at.is_empty() {
                        "1"
                    } else {
                        &item.starred_at
                    };
                    stmt.execute(params![ts, item.id])?;
                }
            }
            tx.execute("UPDATE album SET starred_at = ''", [])?;
            {
                let mut stmt = tx.prepare("UPDATE album SET starred_at = ?1 WHERE id = ?2")?;
                for item in &starred.albums {
                    let ts = if item.starred_at.is_empty() {
                        "1"
                    } else {
                        &item.starred_at
                    };
                    stmt.execute(params![ts, item.id])?;
                }
            }
            tx.execute("UPDATE song SET starred_at = ''", [])?;
            {
                let mut stmt = tx.prepare("UPDATE song SET starred_at = ?1 WHERE id = ?2")?;
                for item in &starred.songs {
                    let ts = if item.starred_at.is_empty() {
                        "1"
                    } else {
                        &item.starred_at
                    };
                    stmt.execute(params![ts, item.id])?;
                }
            }
            Ok(())
        })
    }

    /// Remove artists, albums, and songs that no sync since `generation` has seen, except pinned offline items.
    pub fn prune(&mut self, generation: i32) -> StoreResult<()> {
        let needed_songs = "SELECT song_id FROM offline_pin_member";
        let needed_albums = format!(
            "SELECT album_id FROM song WHERE id IN ({needed_songs}) UNION SELECT item_id FROM offline_pin WHERE kind = 1"
        );
        let needed_artists = format!(
            "SELECT artist_id FROM song WHERE id IN ({needed_songs}) UNION SELECT artist_id FROM album WHERE id IN ({needed_albums})"
        );
        self.run_in_tx(|tx| {
            tx.execute(
                &format!("DELETE FROM song WHERE seen < ?1 AND id NOT IN ({needed_songs})"),
                [generation],
            )?;
            tx.execute(
                &format!("DELETE FROM album WHERE seen < ?1 AND id NOT IN ({needed_albums})"),
                [generation],
            )?;
            tx.execute(
                &format!("DELETE FROM artist WHERE seen < ?1 AND id NOT IN ({needed_artists})"),
                [generation],
            )?;
            Ok(())
        })
    }

    /// Copy the cover art id from the album to songs that have no cover art id.
    pub fn fill_song_cover_art_from_albums(&mut self) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "UPDATE song SET cover_art_id = (SELECT cover_art_id FROM album WHERE album.id = song.album_id) \
                 WHERE cover_art_id = '' AND album_id <> ''",
                [],
            )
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

    /// Return the star timestamp text of an item, or empty when unstarred or absent.
    pub fn starred_at(&self, kind: ItemKind, id: &str) -> StoreResult<String> {
        let conn = self.connection()?;
        let sql = format!("SELECT starred_at FROM {} WHERE id = ?1", table_of(kind));
        let value = conn
            .query_row(&sql, [id], |row| text_col(row, 0))
            .optional()?;
        Ok(value.unwrap_or_default())
    }

    /// Star an item with timestamp text, or unstar it with an empty string.
    pub fn set_starred_at(
        &mut self,
        kind: ItemKind,
        id: &str,
        starred_at: &str,
    ) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            let sql = format!(
                "UPDATE {} SET starred_at = ?1 WHERE id = ?2",
                table_of(kind)
            );
            conn.execute(&sql, params![starred_at, id])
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

    /// Return the rating of a song from 1 to 5, or 0 when unrated or absent.
    pub fn song_rating(&self, id: &str) -> StoreResult<i32> {
        let conn = self.connection()?;
        let rating = conn
            .query_row("SELECT rating FROM song WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(rating.unwrap_or(0))
    }

    /// Set the rating of a song, clamped to 0..=5.
    pub fn set_song_rating(&mut self, id: &str, rating: i32) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "UPDATE song SET rating = ?1 WHERE id = ?2",
                params![rating.clamp(0, 5), id],
            )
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

    /// Increment the cached play count of a song by one.
    pub fn add_song_play(&mut self, id: &str) -> StoreResult<()> {
        let result = {
            let conn = match self.connection() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "UPDATE song SET play_count = play_count + 1 WHERE id = ?1",
                [id],
            )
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

    /// Fetch a page of items matching `query`.
    pub fn fetch(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<LibraryItem>> {
        let conn = self.connection()?;
        let mut parts = select_parts(query);
        let sql = format!(
            "SELECT {} FROM {}{} ORDER BY {} LIMIT ? OFFSET ?",
            parts.columns,
            parts.from,
            where_clause(&parts),
            parts.order_by
        );
        parts.binds.push(Value::Integer(i64::from(limit)));
        parts.binds.push(Value::Integer(i64::from(offset)));

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(parts.binds.iter()), |row| {
            match query.entity {
                LibraryEntity::Album => Ok(LibraryItem::Album(album_from_row(row)?)),
                LibraryEntity::Artist => Ok(LibraryItem::Artist(artist_from_row(row)?)),
                LibraryEntity::Song => Ok(LibraryItem::Song(song_from_row(row)?)),
                LibraryEntity::Genre => Ok(LibraryItem::Genre(genre_from_row(row)?)),
                LibraryEntity::Playlist => Ok(LibraryItem::Playlist(playlist_from_row(row)?)),
            }
        })?;

        let mut items = Vec::new();
        for item in rows {
            items.push(item?);
        }
        Ok(items)
    }

    /// Fetch a page of albums for `query`.
    pub fn fetch_albums(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<Album>> {
        let mut q = query.clone();
        q.entity = LibraryEntity::Album;
        self.fetch(&q, offset, limit).map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Album(album) => Some(album),
                    _ => None,
                })
                .collect()
        })
    }

    /// Fetch a page of artists for `query`.
    pub fn fetch_artists(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<Artist>> {
        let mut q = query.clone();
        q.entity = LibraryEntity::Artist;
        self.fetch(&q, offset, limit).map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Artist(artist) => Some(artist),
                    _ => None,
                })
                .collect()
        })
    }

    /// Fetch a page of songs for `query`.
    pub fn fetch_songs(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<Song>> {
        let mut q = query.clone();
        q.entity = LibraryEntity::Song;
        self.fetch(&q, offset, limit).map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Song(song) => Some(song),
                    _ => None,
                })
                .collect()
        })
    }

    /// Fetch a page of genres for `query`.
    pub fn fetch_genres(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<Genre>> {
        let mut q = query.clone();
        q.entity = LibraryEntity::Genre;
        self.fetch(&q, offset, limit).map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Genre(genre) => Some(genre),
                    _ => None,
                })
                .collect()
        })
    }

    /// Fetch a page of playlists for `query`.
    pub fn fetch_playlists(
        &self,
        query: &LibraryQuery,
        offset: i32,
        limit: i32,
    ) -> StoreResult<Vec<Playlist>> {
        let mut q = query.clone();
        q.entity = LibraryEntity::Playlist;
        self.fetch(&q, offset, limit).map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Playlist(playlist) => Some(playlist),
                    _ => None,
                })
                .collect()
        })
    }

    /// The sections of the list that `query` describes, in the order of the list: the letter and the offset of the first row of each.
    /// A section is a run of rows with the same letter, so a letter that comes twice in the order (a symbol that sorts after `z`)
    /// gives two sections, and the list shows a header at the start of each. The list has no sections when it is not
    /// ordered by name (a year, a count): the answer is empty. One SQL query reads the first character of the sort key of each row.
    pub fn sections(&self, query: &LibraryQuery) -> StoreResult<Vec<Section>> {
        let parts = select_parts(query);
        if !parts.order_by.starts_with(NAME_ORDER_PREFIX) {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT substr(sort_key, 1, 1) FROM {}{} ORDER BY {}",
            parts.from,
            where_clause(&parts),
            parts.order_by
        );
        let mut stmt = self.connection()?.prepare(&sql)?;
        let firsts =
            stmt.query_map(params_from_iter(parts.binds.iter()), |row| text_col(row, 0))?;
        let mut sections: Vec<Section> = Vec::new();
        for (offset, first) in firsts.enumerate() {
            let letter = section_of(&first?);
            if sections.last().is_none_or(|last| last.letter != letter) {
                sections.push(Section {
                    letter,
                    offset: i32::try_from(offset).unwrap_or(i32::MAX),
                });
            }
        }
        Ok(sections)
    }

    /// Count all items matching `query`.
    pub fn count(&self, query: &LibraryQuery) -> StoreResult<i32> {
        let conn = self.connection()?;
        let parts = select_parts(query);
        let sql = format!(
            "SELECT COUNT(*) FROM {}{}",
            parts.from,
            where_clause(&parts)
        );
        let count: i32 =
            conn.query_row(&sql, params_from_iter(parts.binds.iter()), |row| row.get(0))?;
        Ok(count)
    }

    /// Return cached songs with any of the given ids, in no fixed order.
    pub fn songs_by_ids(&self, ids: &[String]) -> StoreResult<Vec<Song>> {
        let conn = self.connection()?;
        let mut songs = Vec::new();
        for chunk in ids.chunks(CHUNK_SIZE) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!("SELECT {SONG_COLUMNS} FROM song WHERE id IN ({marks})");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(chunk.iter()), song_from_row)?;
            for item in rows {
                songs.push(item?);
            }
        }
        Ok(songs)
    }

    /// Return the ids from `ids` that have no album row in the cache.
    pub fn missing_album_ids(&self, ids: &[String]) -> StoreResult<Vec<String>> {
        let conn = self.connection()?;
        let mut missing: BTreeSet<String> = ids.iter().cloned().collect();
        for chunk in ids.chunks(CHUNK_SIZE) {
            let marks = vec!["?"; chunk.len()].join(",");
            let sql = format!("SELECT id FROM album WHERE id IN ({marks})");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(chunk.iter()), |row| text_col(row, 0))?;
            for item in rows {
                missing.remove(&item?);
            }
        }
        Ok(missing.into_iter().collect())
    }

    /// Return all album ids sorted by id.
    pub fn album_ids(&self) -> StoreResult<Vec<String>> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare("SELECT id FROM album ORDER BY id")?;
        let rows = stmt.query_map([], |row| text_col(row, 0))?;
        let mut ids = Vec::new();
        for item in rows {
            ids.push(item?);
        }
        Ok(ids)
    }

    /// Return all playlist ids sorted by id.
    pub fn playlist_ids(&self) -> StoreResult<Vec<String>> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare("SELECT id FROM playlist ORDER BY id")?;
        let rows = stmt.query_map([], |row| text_col(row, 0))?;
        let mut ids = Vec::new();
        for item in rows {
            ids.push(item?);
        }
        Ok(ids)
    }

    /// Return one album by id when present in the cache.
    pub fn album_by_id(&self, album_id: &str) -> StoreResult<Option<Album>> {
        let conn = self.connection()?;
        let sql = format!("SELECT {ALBUM_COLUMNS} FROM album WHERE id = ?1");
        let album = conn
            .query_row(&sql, [album_id], album_from_row)
            .optional()?;
        Ok(album)
    }

    /// Return one album matching a `cover_art_id` when present in the cache.
    pub fn album_by_cover_art_id(&self, cover_art_id: &str) -> StoreResult<Option<Album>> {
        if cover_art_id.is_empty() {
            return Ok(None);
        }
        let conn = self.connection()?;
        let sql = format!("SELECT {ALBUM_COLUMNS} FROM album WHERE cover_art_id = ?1 LIMIT 1");
        let album = conn
            .query_row(&sql, [cover_art_id], album_from_row)
            .optional()?;
        Ok(album)
    }

    /// Return one artist by id when present in the cache.
    pub fn artist_by_id(&self, artist_id: &str) -> StoreResult<Option<Artist>> {
        let conn = self.connection()?;
        let sql = format!("SELECT {ARTIST_COLUMNS} FROM artist WHERE id = ?1");
        let artist = conn
            .query_row(&sql, [artist_id], artist_from_row)
            .optional()?;
        Ok(artist)
    }

    /// Match candidate artist names against the local library (case-insensitive), excluding `exclude_id`,
    /// preserving the candidate order and deduplicating by artist id, up to `limit` matches.
    pub fn match_artists_by_names_nocase(
        &self,
        names: &[String],
        exclude_id: &str,
        limit: usize,
    ) -> StoreResult<Vec<Artist>> {
        if names.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.connection()?;
        let sql = format!("SELECT {ARTIST_COLUMNS} FROM artist WHERE name = ?1 COLLATE NOCASE");
        let mut stmt = conn.prepare(&sql)?;
        let mut matched = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for name in names {
            if matched.len() >= limit {
                break;
            }
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            let rows = stmt.query_map([trimmed], artist_from_row)?;
            for row in rows {
                let artist = row?;
                if artist.id != exclude_id && seen.insert(artist.id.clone()) {
                    matched.push(artist);
                    if matched.len() >= limit {
                        break;
                    }
                }
            }
        }
        Ok(matched)
    }

    /// Return one playlist by id when present in the cache.
    pub fn playlist_by_id(&self, playlist_id: &str) -> StoreResult<Option<Playlist>> {
        let conn = self.connection()?;
        let sql = format!("SELECT {PLAYLIST_COLUMNS} FROM playlist WHERE id = ?1");
        let playlist = conn
            .query_row(&sql, [playlist_id], playlist_from_row)
            .optional()?;
        Ok(playlist)
    }

    /// Return the song ids of a playlist in playlist order.
    pub fn playlist_song_ids(&self, playlist_id: &str) -> StoreResult<Vec<String>> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare(
            "SELECT song_id FROM playlist_song WHERE playlist_id = ?1 ORDER BY position",
        )?;
        let rows = stmt.query_map([playlist_id], |row| text_col(row, 0))?;
        let mut ids = Vec::new();
        for item in rows {
            ids.push(item?);
        }
        Ok(ids)
    }
}
