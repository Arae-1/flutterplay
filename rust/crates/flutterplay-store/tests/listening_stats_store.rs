// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_store::{LibraryStore, ListeningStatsStore, PlayHistoryStore};
use flutterplay_types::{Album, Artist, Song};

fn make_song(
    id: &str,
    title: &str,
    artist_id: &str,
    artist_name: &str,
    album_id: &str,
    album_name: &str,
    duration_ms: i64,
) -> Song {
    Song {
        id: id.to_owned(),
        title: title.to_owned(),
        artist_id: artist_id.to_owned(),
        artist_name: artist_name.to_owned(),
        album_id: album_id.to_owned(),
        album_name: album_name.to_owned(),
        duration_ms,
        cover_art_id: format!("cov-{album_id}"),
        ..Song::default()
    }
}

fn local_ms(
    library: &LibraryStore,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
) -> i64 {
    let conn = library.connection().expect("conn");
    let ts = format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:00");
    let secs: i64 = conn
        .query_row(
            "SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)",
            [&ts],
            |row| row.get(0),
        )
        .expect("strftime");
    secs * 1000
}

#[test]
fn empty_history_gives_zero_totals_and_empty_lists() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let stats = ListeningStatsStore::new(&library);

    let summary = stats.summary(0, 0).expect("summary");
    assert_eq!(summary.total_plays, 0);
    assert_eq!(summary.total_duration_ms, 0);
    assert_eq!(summary.unique_songs, 0);
    assert_eq!(summary.unique_albums, 0);
    assert_eq!(summary.unique_artists, 0);
    assert!(stats.top_artists(0, 10, 0).expect("artists").is_empty());
    assert!(stats.top_albums(0, 10, 0).expect("albums").is_empty());
    assert!(stats.top_songs(0, 10, 0).expect("songs").is_empty());
    assert!(stats.daily_plays(0, 0).expect("daily").is_empty());
}

#[test]
fn summary_and_top_lists_follow_time_bounds_and_limits() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let history = PlayHistoryStore::new(&library);

    let s1 = make_song(
        "s1",
        "Alpha",
        "ar1",
        "Artist One",
        "al1",
        "Album One",
        100_000,
    );
    let s2 = make_song(
        "s2",
        "Beta",
        "ar1",
        "Artist One",
        "al2",
        "Album Two",
        200_000,
    );
    let s3 = make_song(
        "s3",
        "Gamma",
        "ar2",
        "Artist Two",
        "al3",
        "Album Three",
        300_000,
    );

    history
        .add(&s3, local_ms(&library, 2026, 11, 1, 10, 0))
        .expect("add");
    history
        .add(&s1, local_ms(&library, 2026, 11, 10, 9, 0))
        .expect("add");
    history
        .add(&s1, local_ms(&library, 2026, 11, 10, 11, 0))
        .expect("add");
    history
        .add(&s2, local_ms(&library, 2026, 11, 12, 14, 0))
        .expect("add");
    history
        .add(&s3, local_ms(&library, 2026, 11, 12, 16, 0))
        .expect("add");

    let stats = ListeningStatsStore::new(&library);

    let all_summary = stats.summary(0, 0).expect("summary");
    assert_eq!(all_summary.total_plays, 5);
    assert_eq!(
        all_summary.total_duration_ms,
        100_000 + 100_000 + 200_000 + 300_000 + 300_000
    );
    assert_eq!(all_summary.unique_songs, 3);
    assert_eq!(all_summary.unique_albums, 3);
    assert_eq!(all_summary.unique_artists, 2);

    let since_day2 = local_ms(&library, 2026, 11, 10, 0, 0);
    let recent_summary = stats.summary(since_day2, 0).expect("summary");
    assert_eq!(recent_summary.total_plays, 4);
    assert_eq!(
        recent_summary.total_duration_ms,
        100_000 + 100_000 + 200_000 + 300_000
    );
    assert_eq!(recent_summary.unique_songs, 3);
    assert_eq!(recent_summary.unique_albums, 3);
    assert_eq!(recent_summary.unique_artists, 2);

    let artists = stats.top_artists(since_day2, 10, 0).expect("top artists");
    assert_eq!(artists.len(), 2);
    assert_eq!(artists[0].artist_id, "ar1");
    assert_eq!(artists[0].artist_name, "Artist One");
    assert_eq!(artists[0].play_count, 3);
    assert_eq!(artists[0].total_duration_ms, 400_000);
    assert_eq!(artists[1].artist_id, "ar2");
    assert_eq!(artists[1].play_count, 1);
    assert_eq!(stats.top_artists(since_day2, 1, 0).expect("limit").len(), 1);

    let albums = stats.top_albums(since_day2, 2, 0).expect("top albums");
    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].album_id, "al1");
    assert_eq!(albums[0].play_count, 2);
    assert_eq!(albums[0].cover_art_id, "cov-al1");
    assert_eq!(albums[1].album_id, "al3");
    assert_eq!(albums[1].play_count, 1);

    let songs = stats.top_songs(since_day2, 2, 0).expect("top songs");
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].song_id, "s1");
    assert_eq!(songs[0].play_count, 2);
    assert_eq!(songs[0].duration_ms, 100_000);
    assert_eq!(songs[0].song.id, "s1");
    assert_eq!(songs[1].song_id, "s3");
}

#[test]
fn top_song_uses_library_song_when_present() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let generation = library.next_generation().expect("gen");

    let artist = Artist {
        id: "ar1".to_owned(),
        name: "Artist One".to_owned(),
        ..Artist::default()
    };
    library
        .upsert_artists(&[artist], generation)
        .expect("upsert artist");

    let album = Album {
        id: "al1".to_owned(),
        name: "Album One".to_owned(),
        artist_id: "ar1".to_owned(),
        artist_name: "Artist One".to_owned(),
        ..Album::default()
    };
    library
        .upsert_albums(&[album], generation)
        .expect("upsert album");

    let mut cached = make_song(
        "s1",
        "Updated Title",
        "ar1",
        "Artist One",
        "al1",
        "Album One",
        210_000,
    );
    cached.starred_at = "2026-11-10T00:00:00Z".to_owned();
    library
        .upsert_songs(&[cached], generation)
        .expect("upsert song");

    let old_copy = make_song(
        "s1",
        "Old Title",
        "ar1",
        "Artist One",
        "al1",
        "Album One",
        210_000,
    );
    let ts = local_ms(&library, 2026, 11, 15, 12, 0);
    PlayHistoryStore::new(&library)
        .add(&old_copy, ts)
        .expect("add");

    let songs = ListeningStatsStore::new(&library)
        .top_songs(0, 10, 0)
        .expect("top songs");
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].title, "Updated Title");
    assert!(songs[0].song.is_starred());
}

#[test]
fn daily_plays_group_by_local_day_and_fill_bounded_window() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let s1 = make_song("s1", "Song", "ar1", "Artist", "al1", "Album", 180_000);

    let t1 = local_ms(&library, 2026, 11, 10, 8, 0);
    let t2 = local_ms(&library, 2026, 11, 10, 22, 0);
    let t3 = local_ms(&library, 2026, 11, 12, 15, 0);
    let start = local_ms(&library, 2026, 11, 10, 0, 0);
    let end = local_ms(&library, 2026, 11, 12, 23, 0);

    let history = PlayHistoryStore::new(&library);
    history.add(&s1, t1).expect("add");
    history.add(&s1, t2).expect("add");
    history.add(&s1, t3).expect("add");

    let stats = ListeningStatsStore::new(&library);
    let bounded = stats.daily_plays(start, end).expect("bounded");
    assert_eq!(bounded.len(), 3);
    assert_eq!(bounded[0].date, "2026-11-10");
    assert_eq!(bounded[0].play_count, 2);
    assert_eq!(bounded[1].date, "2026-11-11");
    assert_eq!(bounded[1].play_count, 0);
    assert_eq!(bounded[2].date, "2026-11-12");
    assert_eq!(bounded[2].play_count, 1);

    let all = stats.daily_plays(0, 0).expect("all");
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].date, "2026-11-10");
    assert_eq!(all[0].play_count, 2);
    assert_eq!(all[1].date, "2026-11-12");
    assert_eq!(all[1].play_count, 1);
}

#[test]
fn report_returns_full_listening_stats() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let ts = local_ms(&library, 2026, 11, 18, 14, 0);
    PlayHistoryStore::new(&library)
        .add(
            &make_song("s1", "Track", "ar1", "Artist", "al1", "Album", 150_000),
            ts,
        )
        .expect("add");

    let report = ListeningStatsStore::new(&library)
        .report(0, 0, 10)
        .expect("report");
    assert_eq!(report.summary.total_plays, 1);
    assert_eq!(report.summary.total_duration_ms, 150_000);
    assert_eq!(report.top_artists.len(), 1);
    assert_eq!(report.top_albums.len(), 1);
    assert_eq!(report.top_songs.len(), 1);
    assert_eq!(report.daily_plays.len(), 1);
    assert_eq!(report.daily_plays[0].date, "2026-11-18");
}
