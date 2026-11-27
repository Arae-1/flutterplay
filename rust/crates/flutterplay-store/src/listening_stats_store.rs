// SPDX-License-Identifier: GPL-3.0-or-later
//! Listening statistics computed from `play_history`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use flutterplay_types::Song;
use rusqlite::types::Value;
use rusqlite::{Connection, Row, params_from_iter};

use crate::error::StoreResult;
use crate::library_store::LibraryStore;

const MAX_FILLED_DAYS: i64 = 400;

/// Summary values for a listening period.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListeningSummary {
    pub total_plays: i32,
    pub total_duration_ms: i64,
    pub unique_songs: i32,
    pub unique_albums: i32,
    pub unique_artists: i32,
}

/// Play count and duration for one artist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TopArtistStat {
    pub artist_id: String,
    pub artist_name: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

/// Play count and duration for one album.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TopAlbumStat {
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_art_id: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

impl TopAlbumStat {
    /// Return the cover art identifier, or the album identifier when cover art is empty.
    pub fn cover_art_key(&self) -> &str {
        if self.cover_art_id.is_empty() {
            &self.album_id
        } else {
            &self.cover_art_id
        }
    }
}

/// Play count and song fields for one song.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TopSongStat {
    pub song_id: String,
    pub title: String,
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_art_id: String,
    pub duration_ms: i64,
    pub play_count: i32,
    pub song: Song,
}

impl TopSongStat {
    /// Return the cover art key of the song.
    pub fn cover_art_key(&self) -> &str {
        self.song.cover_art_key()
    }
}

/// Play count for one local calendar day (`YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DailyPlayCount {
    pub date: String,
    pub play_count: i32,
}

/// Complete listening statistics for a period.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListeningStatsReport {
    pub summary: ListeningSummary,
    pub top_artists: Vec<TopArtistStat>,
    pub top_albums: Vec<TopAlbumStat>,
    pub top_songs: Vec<TopSongStat>,
    pub daily_plays: Vec<DailyPlayCount>,
}

fn text_col(row: &Row<'_>, index: usize) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

fn time_filter(
    since_ms: i64,
    until_ms: i64,
    extra_condition: Option<&str>,
    binds: &mut Vec<Value>,
) -> String {
    let mut clauses = Vec::new();
    if let Some(extra) = extra_condition
        && !extra.is_empty()
    {
        clauses.push(extra.to_owned());
    }
    if since_ms > 0 {
        clauses.push("played_at >= ?".to_owned());
        binds.push(Value::Integer(since_ms));
    }
    if until_ms > 0 {
        clauses.push("played_at <= ?".to_owned());
        binds.push(Value::Integer(until_ms));
    }
    if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    }
}

fn parse_iso_date(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.split('-');
    let year_part = parts.next()?;
    let (year, month_part, day_part) = if year_part.is_empty() {
        // Negative year string starts with '-'.
        let abs_year = parts.next()?;
        let y = -abs_year.parse::<i32>().ok()?;
        (y, parts.next()?, parts.next()?)
    } else {
        (year_part.parse::<i32>().ok()?, parts.next()?, parts.next()?)
    };
    if parts.next().is_some() {
        return None;
    }
    let month = month_part.parse::<u32>().ok()?;
    let day = day_part.parse::<u32>().ok()?;
    Some((year, month, day))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

fn format_iso_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn local_day_from_ms(conn: &Connection, ms: i64) -> StoreResult<Option<i64>> {
    let secs = ms.div_euclid(1000);
    let date_text: Option<String> = conn
        .prepare_cached("SELECT date(?1, 'unixepoch', 'localtime')")?
        .query_row([secs], |row| row.get(0))?;
    Ok(date_text
        .as_deref()
        .and_then(parse_iso_date)
        .map(|(y, m, d)| days_from_civil(y, m, d)))
}

/// Reads listening statistics from the `play_history` table on `LibraryStore`.
pub struct ListeningStatsStore<'a> {
    library: &'a LibraryStore,
}

impl<'a> ListeningStatsStore<'a> {
    /// Create a listening stats store bound to `library`.
    pub fn new(library: &'a LibraryStore) -> Self {
        Self { library }
    }

    /// Return summary counts for plays with `played_at >= since_ms` and optional `until_ms`.
    /// Values of 0 or less disable that bound.
    pub fn summary(&self, since_ms: i64, until_ms: i64) -> StoreResult<ListeningSummary> {
        let conn = self.library.connection()?;
        let mut binds = Vec::new();
        let filter = time_filter(since_ms, until_ms, None, &mut binds);
        let sql = format!(
            "SELECT COUNT(*), COALESCE(SUM(MAX(0, duration_ms)), 0), \
             COUNT(DISTINCT NULLIF(CASE WHEN song_id <> '' THEN song_id ELSE title END, '')), \
             COUNT(DISTINCT NULLIF(CASE WHEN album_id <> '' THEN album_id ELSE album_name END, '')), \
             COUNT(DISTINCT NULLIF(CASE WHEN artist_id <> '' THEN artist_id ELSE artist_name END, '')) \
             FROM play_history{filter}"
        );
        let result = conn.query_row(&sql, params_from_iter(binds.iter()), |row| {
            Ok(ListeningSummary {
                total_plays: row.get(0)?,
                total_duration_ms: row.get(1)?,
                unique_songs: row.get(2)?,
                unique_albums: row.get(3)?,
                unique_artists: row.get(4)?,
            })
        })?;
        Ok(result)
    }

    /// Return top artists ordered by play count descending.
    pub fn top_artists(
        &self,
        since_ms: i64,
        limit: i32,
        until_ms: i64,
    ) -> StoreResult<Vec<TopArtistStat>> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let conn = self.library.connection()?;
        let mut binds = Vec::new();
        let filter = time_filter(
            since_ms,
            until_ms,
            Some("(artist_id <> '' OR artist_name <> '')"),
            &mut binds,
        );
        binds.push(Value::Integer(i64::from(limit)));

        let sql = format!(
            "SELECT artist_id, artist_name, COUNT(*) AS play_count, \
             COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) \
             FROM play_history{filter} \
             GROUP BY CASE WHEN artist_id <> '' THEN artist_id ELSE artist_name END \
             ORDER BY play_count DESC, total_duration_ms DESC, artist_name COLLATE NOCASE ASC \
             LIMIT ?"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(binds.iter()), |row| {
            Ok(TopArtistStat {
                artist_id: text_col(row, 0)?,
                artist_name: text_col(row, 1)?,
                play_count: row.get(2)?,
                total_duration_ms: row.get(3)?,
            })
        })?;

        let mut items = Vec::new();
        for item in rows {
            items.push(item?);
        }
        Ok(items)
    }

    /// Return top albums ordered by play count descending.
    pub fn top_albums(
        &self,
        since_ms: i64,
        limit: i32,
        until_ms: i64,
    ) -> StoreResult<Vec<TopAlbumStat>> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let conn = self.library.connection()?;
        let mut binds = Vec::new();
        let filter = time_filter(
            since_ms,
            until_ms,
            Some("(album_id <> '' OR album_name <> '')"),
            &mut binds,
        );
        binds.push(Value::Integer(i64::from(limit)));

        let sql = format!(
            "SELECT album_id, album_name, artist_id, artist_name, cover_art_id, \
             COUNT(*) AS play_count, COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) \
             FROM play_history{filter} \
             GROUP BY CASE WHEN album_id <> '' THEN album_id ELSE album_name END \
             ORDER BY play_count DESC, total_duration_ms DESC, album_name COLLATE NOCASE ASC \
             LIMIT ?"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(binds.iter()), |row| {
            Ok(TopAlbumStat {
                album_id: text_col(row, 0)?,
                album_name: text_col(row, 1)?,
                artist_id: text_col(row, 2)?,
                artist_name: text_col(row, 3)?,
                cover_art_id: text_col(row, 4)?,
                play_count: row.get(5)?,
                total_duration_ms: row.get(6)?,
            })
        })?;

        let mut items = Vec::new();
        for item in rows {
            items.push(item?);
        }
        Ok(items)
    }

    /// Return top songs ordered by play count descending.
    /// Merge current fields from the library cache when the song id exists there.
    pub fn top_songs(
        &self,
        since_ms: i64,
        limit: i32,
        until_ms: i64,
    ) -> StoreResult<Vec<TopSongStat>> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let conn = self.library.connection()?;
        let mut binds = Vec::new();
        let filter = time_filter(
            since_ms,
            until_ms,
            Some("(song_id <> '' OR title <> '')"),
            &mut binds,
        );
        binds.push(Value::Integer(i64::from(limit)));

        let sql = format!(
            "SELECT song_id, title, album_id, album_name, artist_id, artist_name, cover_art_id, duration_ms, \
             COUNT(*) AS play_count, COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) \
             FROM play_history{filter} \
             GROUP BY CASE WHEN song_id <> '' THEN song_id ELSE title END \
             ORDER BY play_count DESC, total_duration_ms DESC, title COLLATE NOCASE ASC \
             LIMIT ?"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(binds.iter()), |row| {
            let song_id = text_col(row, 0)?;
            let title = text_col(row, 1)?;
            let album_id = text_col(row, 2)?;
            let album_name = text_col(row, 3)?;
            let artist_id = text_col(row, 4)?;
            let artist_name = text_col(row, 5)?;
            let cover_art_id = text_col(row, 6)?;
            let duration_ms: i64 = row.get(7)?;
            let play_count: i32 = row.get(8)?;

            let song = Song {
                id: song_id.clone(),
                title: title.clone(),
                album_id: album_id.clone(),
                album_name: album_name.clone(),
                artist_id: artist_id.clone(),
                artist_name: artist_name.clone(),
                cover_art_id: cover_art_id.clone(),
                duration_ms,
                ..Song::default()
            };
            Ok(TopSongStat {
                song_id,
                title,
                album_id,
                album_name,
                artist_id,
                artist_name,
                cover_art_id,
                duration_ms,
                play_count,
                song,
            })
        })?;

        let mut items = Vec::new();
        let mut id_set = BTreeSet::new();
        for item in rows {
            let stat = item?;
            if !stat.song_id.is_empty() {
                id_set.insert(stat.song_id.clone());
            }
            items.push(stat);
        }

        if !id_set.is_empty() {
            let ids: Vec<String> = id_set.into_iter().collect();
            let mut known = HashMap::new();
            for song in self.library.songs_by_ids(&ids)? {
                known.insert(song.id.clone(), song);
            }
            for stat in &mut items {
                if let Some(song) = known.get(&stat.song_id) {
                    stat.song = song.clone();
                    stat.title = song.title.clone();
                    stat.album_id = song.album_id.clone();
                    stat.album_name = song.album_name.clone();
                    stat.artist_id = song.artist_id.clone();
                    stat.artist_name = song.artist_name.clone();
                    stat.cover_art_id = song.cover_art_id.clone();
                    stat.duration_ms = song.duration_ms;
                }
            }
        }
        Ok(items)
    }

    /// Return play counts grouped by local calendar day (`YYYY-MM-DD`) in ascending date order.
    /// Fill days with 0 plays when `since_ms > 0`, `now_ms >= since_ms`, and the span is at most 400 days.
    pub fn daily_plays(&self, since_ms: i64, now_ms: i64) -> StoreResult<Vec<DailyPlayCount>> {
        let conn = self.library.connection()?;
        let mut binds = Vec::new();
        let filter = time_filter(since_ms, now_ms, None, &mut binds);
        let sql = format!("SELECT played_at FROM play_history{filter} ORDER BY played_at ASC");

        let mut counts: BTreeMap<i64, i32> = BTreeMap::new();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(binds.iter()), |row| row.get::<_, i64>(0))?;
        let mut timestamps = Vec::new();
        for item in rows {
            timestamps.push(item?);
        }
        for ts in timestamps {
            if let Some(day) = local_day_from_ms(conn, ts)? {
                *counts.entry(day).or_insert(0) += 1;
            }
        }

        if since_ms > 0
            && now_ms >= since_ms
            && let (Some(start_day), Some(end_day)) = (
                local_day_from_ms(conn, since_ms)?,
                local_day_from_ms(conn, now_ms)?,
            )
            && start_day <= end_day
            && (end_day - start_day) <= MAX_FILLED_DAYS
        {
            let mut result = Vec::with_capacity((end_day - start_day) as usize + 1);
            for day in start_day..=end_day {
                result.push(DailyPlayCount {
                    date: format_iso_date(day),
                    play_count: counts.get(&day).copied().unwrap_or(0),
                });
            }
            return Ok(result);
        }

        let result = counts
            .into_iter()
            .map(|(day, play_count)| DailyPlayCount {
                date: format_iso_date(day),
                play_count,
            })
            .collect();
        Ok(result)
    }

    /// Return the full statistics report for the active window.
    pub fn report(
        &self,
        since_ms: i64,
        now_ms: i64,
        limit: i32,
    ) -> StoreResult<ListeningStatsReport> {
        Ok(ListeningStatsReport {
            summary: self.summary(since_ms, now_ms)?,
            top_artists: self.top_artists(since_ms, limit, now_ms)?,
            top_albums: self.top_albums(since_ms, limit, now_ms)?,
            top_songs: self.top_songs(since_ms, limit, now_ms)?,
            daily_plays: self.daily_plays(since_ms, now_ms)?,
        })
    }
}
