// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeSet;

use flutterplay_store::{
    LibraryEntity, LibraryItem, LibraryQuery, LibraryStore, SortContext, SortList, SortSpec,
    default_sort, effective_sort, sort_context_from_name, sort_context_name, sort_field,
    sort_fields, sort_list_from_name, sort_list_name, sort_list_of, sort_songs, sort_text,
};
use flutterplay_types::{Album, Artist, Playlist, Song};
use tempfile::TempDir;

fn make_album(
    id: &str,
    name: &str,
    artist_name: &str,
    year: i32,
    created_at: &str,
    rating: i32,
) -> Album {
    Album {
        id: id.to_owned(),
        name: name.to_owned(),
        artist_id: artist_name.to_lowercase(),
        artist_name: artist_name.to_owned(),
        year,
        created_at: created_at.to_owned(),
        rating,
        ..Album::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn make_song(
    id: &str,
    title: &str,
    artist_name: &str,
    album_id: &str,
    album_name: &str,
    disc: i32,
    track: i32,
    year: i32,
    duration_ms: i64,
    plays: i64,
    rating: i32,
) -> Song {
    Song {
        id: id.to_owned(),
        title: title.to_owned(),
        artist_id: format!("r-{}", artist_name.to_lowercase()),
        artist_name: artist_name.to_owned(),
        album_id: album_id.to_owned(),
        album_name: album_name.to_owned(),
        disc_number: disc,
        track_number: track,
        year,
        duration_ms,
        play_count: plays,
        rating,
        ..Song::default()
    }
}

fn item_ids(rows: Vec<LibraryItem>) -> Vec<String> {
    rows.into_iter()
        .map(|item| match item {
            LibraryItem::Album(a) => a.id,
            LibraryItem::Artist(a) => a.id,
            LibraryItem::Song(s) => s.id,
            LibraryItem::Genre(g) => g.name,
            LibraryItem::Playlist(p) => p.id,
        })
        .collect()
}

fn song_ids(songs: &[Song]) -> Vec<String> {
    songs.iter().map(|s| s.id.clone()).collect()
}

fn query(entity: LibraryEntity, field: &str, descending: bool) -> LibraryQuery {
    LibraryQuery::sorted(entity, field, descending)
}

fn test_songs() -> Vec<Song> {
    vec![
        make_song(
            "s1", "Zulu", "Émile", "al2", "Alb2", 1, 2, 2001, 200_000, 3, 1,
        ),
        make_song(
            "s2", "apple", "emile", "al1", "Alb1", 1, 1, 0, 100_000, 3, 0,
        ),
        make_song(
            "s3", "Éclair", "Bob", "al1", "Alb1", 1, 2, 1999, 100_000, 0, 5,
        ),
        make_song(
            "s4", "Ärger", "bob", "al2", "Alb2", 1, 1, 2001, 300_000, 7, 5,
        ),
        make_song(
            "s5", "apple", "Cat", "al3", "alb3", 2, 1, 1980, 50_000, 0, 0,
        ),
    ]
}

fn check_all(store: &LibraryStore, entity: LibraryEntity, expected: &[(&str, &[&str], &[&str])]) {
    for &(field, asc, desc) in expected {
        assert!(!asc.is_empty());
        let got_asc = item_ids(
            store
                .fetch(&query(entity, field, false), 0, 100)
                .expect("fetch"),
        );
        let expected_asc: Vec<String> = asc.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(got_asc, expected_asc, "ascending field {field}");

        let got_desc = item_ids(
            store
                .fetch(&query(entity, field, true), 0, 100)
                .expect("fetch"),
        );
        let expected_desc: Vec<String> = desc.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(got_desc, expected_desc, "descending field {field}");
    }
}

#[test]
fn albums_sort_by_each_field() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_albums(
            &[
                make_album("a1", "Zebra", "Beta", 2001, "2026-03-01", 5),
                make_album("a2", "Ärger", "alpha", 1999, "", 0),
                make_album("a3", "apple", "Alpha", 0, "2026-01-01", 3),
                make_album("a4", "Éclair", "gamma", 2001, "2026-02-01", 3),
            ],
            1,
        )
        .expect("upsert albums");
    store
        .upsert_songs(
            &[
                make_song("p1", "x", "x", "a1", "", 1, 1, 0, 0, 10, 0),
                make_song("p2", "y", "y", "a1", "", 1, 2, 0, 0, 5, 0),
                make_song("p3", "z", "z", "a2", "", 1, 1, 0, 0, 0, 0),
                make_song("p4", "w", "w", "a3", "", 1, 1, 0, 0, 15, 0),
            ],
            1,
        )
        .expect("upsert songs");

    check_all(
        &store,
        LibraryEntity::Album,
        &[
            (
                sort_field::NAME,
                &["a3", "a2", "a4", "a1"],
                &["a1", "a4", "a2", "a3"],
            ),
            (
                sort_field::ARTIST,
                &["a2", "a3", "a1", "a4"],
                &["a4", "a1", "a2", "a3"],
            ),
            (
                sort_field::YEAR,
                &["a2", "a4", "a1", "a3"],
                &["a4", "a1", "a2", "a3"],
            ),
            (
                sort_field::ADDED,
                &["a3", "a4", "a1", "a2"],
                &["a1", "a4", "a3", "a2"],
            ),
            (
                sort_field::PLAYS,
                &["a2", "a4", "a3", "a1"],
                &["a3", "a1", "a2", "a4"],
            ),
            (
                sort_field::RATING,
                &["a2", "a3", "a4", "a1"],
                &["a1", "a3", "a4", "a2"],
            ),
        ],
    );

    assert_eq!(
        item_ids(
            store
                .fetch(&query(LibraryEntity::Album, "", false), 0, 100)
                .expect("fetch")
        ),
        vec!["a3", "a2", "a4", "a1"]
    );
    assert_eq!(
        item_ids(
            store
                .fetch(&query(LibraryEntity::Album, "nothing", false), 0, 100)
                .expect("fetch")
        ),
        vec!["a3", "a2", "a4", "a1"]
    );

    let by_year = query(LibraryEntity::Album, sort_field::YEAR, true);
    let mut paged = item_ids(store.fetch(&by_year, 0, 2).expect("page 1"));
    paged.extend(item_ids(store.fetch(&by_year, 2, 2).expect("page 2")));
    assert_eq!(paged, vec!["a4", "a1", "a2", "a3"]);
}

#[test]
fn the_sort_name_of_the_server_wins_over_the_name() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut wall = make_album("w", "The Wall", "Pink Floyd", 1979, "", 0);
    wall.sort_name = "wall".to_owned();
    let abbey = make_album("a", "Abbey Road", "The Beatles", 1969, "", 0);
    let plain = make_album("t", "The Plain", "X", 2000, "", 0);
    store
        .upsert_albums(&[wall, abbey, plain], 1)
        .expect("upsert");

    assert_eq!(
        item_ids(
            store
                .fetch(&query(LibraryEntity::Album, sort_field::NAME, false), 0, 10)
                .expect("fetch")
        ),
        vec!["a", "t", "w"]
    );
}

#[test]
fn artists_sort_by_each_field() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let r1 = Artist {
        id: "r1".to_owned(),
        name: "Zed".to_owned(),
        album_count: 2,
        ..Artist::default()
    };
    let r2 = Artist {
        id: "r2".to_owned(),
        name: "émile".to_owned(),
        album_count: 5,
        rating: 4,
        ..Artist::default()
    };
    let r3 = Artist {
        id: "r3".to_owned(),
        name: "Abe".to_owned(),
        album_count: 2,
        rating: 4,
        ..Artist::default()
    };
    store
        .upsert_artists(&[r1, r2, r3], 1)
        .expect("upsert artists");

    let mut a = make_song("s1", "a", "a", "al", "", 1, 1, 0, 0, 5, 0);
    a.artist_id = "r1".to_owned();
    let mut b = make_song("s2", "b", "b", "al", "", 1, 2, 0, 0, 1, 0);
    b.artist_id = "r2".to_owned();
    let mut c = make_song("s3", "c", "c", "al", "", 1, 3, 0, 0, 5, 0);
    c.artist_id = "r3".to_owned();
    store.upsert_songs(&[a, b, c], 1).expect("upsert songs");

    check_all(
        &store,
        LibraryEntity::Artist,
        &[
            (sort_field::NAME, &["r3", "r2", "r1"], &["r1", "r2", "r3"]),
            (sort_field::ALBUMS, &["r3", "r1", "r2"], &["r2", "r3", "r1"]),
            (sort_field::PLAYS, &["r2", "r3", "r1"], &["r3", "r1", "r2"]),
            (sort_field::RATING, &["r1", "r3", "r2"], &["r3", "r2", "r1"]),
        ],
    );
}

#[test]
fn playlists_sort_by_each_field() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let p1 = Playlist {
        id: "p1".to_owned(),
        name: "Mix".to_owned(),
        song_count: 3,
        duration_ms: 100_000,
        updated_at: "2026-01-01".to_owned(),
        ..Playlist::default()
    };
    let p2 = Playlist {
        id: "p2".to_owned(),
        name: "ábc".to_owned(),
        song_count: 1,
        duration_ms: 300_000,
        ..Playlist::default()
    };
    let p3 = Playlist {
        id: "p3".to_owned(),
        name: "Zed".to_owned(),
        song_count: 3,
        duration_ms: 100_000,
        updated_at: "2026-02-01".to_owned(),
        ..Playlist::default()
    };
    store.replace_playlists(&[p1, p2, p3]).expect("replace");

    check_all(
        &store,
        LibraryEntity::Playlist,
        &[
            (sort_field::NAME, &["p2", "p1", "p3"], &["p3", "p1", "p2"]),
            (sort_field::SONGS, &["p2", "p1", "p3"], &["p1", "p3", "p2"]),
            (
                sort_field::DURATION,
                &["p1", "p3", "p2"],
                &["p2", "p1", "p3"],
            ),
            (
                sort_field::CHANGED,
                &["p1", "p3", "p2"],
                &["p3", "p1", "p2"],
            ),
        ],
    );
}

#[test]
fn songs_sort_by_each_field() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let al1 = make_album("al1", "Alb1", "x", 2000, "2026-02-01", 0);
    let al2 = make_album("al2", "Alb2", "x", 2000, "2026-01-01", 0);
    store.upsert_albums(&[al1, al2], 1).expect("upsert albums");
    store.upsert_songs(&test_songs(), 1).expect("upsert songs");

    check_all(
        &store,
        LibraryEntity::Song,
        &[
            (
                sort_field::TITLE,
                &["s2", "s5", "s4", "s3", "s1"],
                &["s1", "s3", "s4", "s2", "s5"],
            ),
            (
                sort_field::ARTIST,
                &["s3", "s4", "s5", "s2", "s1"],
                &["s2", "s1", "s5", "s3", "s4"],
            ),
            (
                sort_field::ALBUM,
                &["s2", "s3", "s4", "s1", "s5"],
                &["s5", "s4", "s1", "s2", "s3"],
            ),
            (
                sort_field::YEAR,
                &["s5", "s3", "s4", "s1", "s2"],
                &["s4", "s1", "s3", "s5", "s2"],
            ),
            (
                sort_field::DURATION,
                &["s5", "s2", "s3", "s1", "s4"],
                &["s4", "s1", "s2", "s3", "s5"],
            ),
            (
                sort_field::ADDED,
                &["s4", "s1", "s2", "s3", "s5"],
                &["s2", "s3", "s4", "s1", "s5"],
            ),
            (
                sort_field::PLAYS,
                &["s5", "s3", "s2", "s1", "s4"],
                &["s4", "s2", "s1", "s5", "s3"],
            ),
            (
                sort_field::RATING,
                &["s2", "s5", "s1", "s4", "s3"],
                &["s4", "s3", "s1", "s2", "s5"],
            ),
        ],
    );
}

#[test]
fn the_sort_in_the_library_and_the_sort_of_songs_in_memory_are_the_same() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut songs = test_songs();
    songs.push(make_song(
        "s6", "Apple", "EMILE", "al1", "alb1", 1, 1, 2001, 100_000, 3, 0,
    ));
    songs.push(make_song(
        "s7", "zulu", "Ëmile", "al9", "ALB9", 1, 1, 0, 0, 0, 0,
    ));
    store.upsert_songs(&songs, 1).expect("upsert");

    for field in [
        sort_field::TITLE,
        sort_field::ARTIST,
        sort_field::ALBUM,
        sort_field::YEAR,
        sort_field::DURATION,
        sort_field::PLAYS,
        sort_field::RATING,
    ] {
        for descending in [false, true] {
            let spec = SortSpec::new(field, descending);
            let mut sorted = songs.clone();
            sort_songs(&mut sorted, &spec);
            let q = query(LibraryEntity::Song, field, descending);
            let from_db = item_ids(store.fetch(&q, 0, 100).expect("fetch"));
            assert_eq!(
                song_ids(&sorted),
                from_db,
                "field {field} desc={descending}"
            );
        }
    }
}

#[test]
fn relevance_keeps_the_order_and_an_unknown_field_changes_nothing() {
    let mut songs = test_songs();
    let original = song_ids(&songs);
    sort_songs(&mut songs, &SortSpec::new(sort_field::RELEVANCE, false));
    assert_eq!(song_ids(&songs), original);
    sort_songs(&mut songs, &SortSpec::new("nothing", true));
    assert_eq!(song_ids(&songs), original);
    sort_songs(&mut songs, &SortSpec::new(sort_field::RELEVANCE, true));
    let reversed: Vec<String> = original.into_iter().rev().collect();
    assert_eq!(song_ids(&songs), reversed);
}

#[test]
fn the_order_of_an_album_and_of_a_playlist() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_songs(
            &[
                make_song("t3", "C", "x", "al", "al", 2, 1, 0, 0, 0, 0),
                make_song("t1", "A", "x", "al", "al", 1, 1, 0, 0, 0, 0),
                make_song("t2", "B", "x", "al", "al", 1, 2, 0, 0, 0, 0),
            ],
            1,
        )
        .expect("upsert");
    store
        .set_playlist_songs("pl", &["t2".to_owned(), "t3".to_owned(), "t1".to_owned()])
        .expect("set playlist");

    let mut album = LibraryQuery::for_entity(LibraryEntity::Song);
    album.album_id = "al".to_owned();
    let mut playlist = LibraryQuery::for_entity(LibraryEntity::Song);
    playlist.playlist_id = "pl".to_owned();

    assert_eq!(
        item_ids(store.fetch(&album, 0, 10).expect("fetch")),
        vec!["t1", "t2", "t3"]
    );
    assert_eq!(
        item_ids(store.fetch(&playlist, 0, 10).expect("fetch")),
        vec!["t2", "t3", "t1"]
    );

    album.sort = SortSpec::new(sort_field::ORDER, true);
    playlist.sort = SortSpec::new(sort_field::ORDER, true);
    assert_eq!(
        item_ids(store.fetch(&album, 0, 10).expect("fetch")),
        vec!["t3", "t2", "t1"]
    );
    assert_eq!(
        item_ids(store.fetch(&playlist, 0, 10).expect("fetch")),
        vec!["t1", "t3", "t2"]
    );

    playlist.sort = SortSpec::new(sort_field::TITLE, false);
    assert_eq!(
        item_ids(store.fetch(&playlist, 0, 10).expect("fetch")),
        vec!["t1", "t2", "t3"]
    );
    playlist.sort = SortSpec::new(sort_field::TITLE, true);
    assert_eq!(
        item_ids(store.fetch(&playlist, 0, 10).expect("fetch")),
        vec!["t3", "t2", "t1"]
    );
    assert_eq!(store.count(&playlist).expect("count"), 3);
}

#[test]
fn a_database_with_old_keys_gets_new_keys_at_open() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut store = LibraryStore::new();
        store.open(&path).expect("open");
        store.upsert_songs(&test_songs(), 1).expect("upsert songs");
        store
            .upsert_albums(
                &[
                    make_album("a1", "Éa", "Ö", 2000, "", 0),
                    make_album("a2", "Eb", "A", 2000, "", 0),
                ],
                1,
            )
            .expect("upsert albums");
        let conn = store.connection().expect("conn");
        conn.execute(
            "UPDATE song SET sort_key = lower(title), artist_key = '', album_key = ''",
            [],
        )
        .expect("downgrade song keys");
        conn.execute(
            "UPDATE album SET sort_key = lower(name), artist_key = ''",
            [],
        )
        .expect("downgrade album keys");
        conn.execute("DELETE FROM sync_state WHERE key = 'sort_key_version'", [])
            .expect("clear version");
    }

    let mut store = LibraryStore::new();
    store.open(&path).expect("reopen");
    assert_eq!(
        item_ids(
            store
                .fetch(&query(LibraryEntity::Album, sort_field::NAME, false), 0, 10)
                .expect("fetch")
        ),
        vec!["a1", "a2"]
    );
    assert_eq!(
        item_ids(
            store
                .fetch(
                    &query(LibraryEntity::Album, sort_field::ARTIST, false),
                    0,
                    10
                )
                .expect("fetch")
        ),
        vec!["a2", "a1"]
    );
    assert_eq!(
        item_ids(
            store
                .fetch(&query(LibraryEntity::Song, sort_field::TITLE, false), 0, 10)
                .expect("fetch")
        ),
        vec!["s2", "s5", "s4", "s3", "s1"]
    );
    assert_eq!(
        item_ids(
            store
                .fetch(
                    &query(LibraryEntity::Song, sort_field::ARTIST, false),
                    0,
                    10
                )
                .expect("fetch")
        ),
        vec!["s3", "s4", "s5", "s2", "s1"]
    );
}

#[test]
fn every_context_offers_its_default_and_the_saved_field_wins_only_when_it_fits() {
    let contexts = [
        SortContext::Albums,
        SortContext::ArtistAlbums,
        SortContext::Artists,
        SortContext::Songs,
        SortContext::AlbumSongs,
        SortContext::PlaylistSongs,
        SortContext::SearchSongs,
        SortContext::Playlists,
        SortContext::History,
    ];

    for context in contexts {
        let fields = sort_fields(context);
        assert!(!fields.is_empty());
        assert!(fields.contains(&default_sort(context).field.as_str()));
        let unique: BTreeSet<&str> = fields.iter().copied().collect();
        assert_eq!(unique.len(), fields.len());
        assert_eq!(
            sort_context_from_name(sort_context_name(context)),
            Some(context)
        );
        assert_eq!(
            effective_sort(context, &SortSpec::default()),
            default_sort(context)
        );
        assert_eq!(
            effective_sort(context, &SortSpec::new("nothing", true)),
            default_sort(context)
        );
        let saved = SortSpec::new(*fields.last().expect("last"), true);
        assert_eq!(effective_sort(context, &saved), saved);
    }

    let order = SortSpec::new(sort_field::ORDER, true);
    assert_eq!(effective_sort(SortContext::AlbumSongs, &order), order);
    assert_eq!(
        effective_sort(SortContext::Songs, &order),
        default_sort(SortContext::Songs)
    );
    assert_eq!(
        effective_sort(
            SortContext::ArtistAlbums,
            &SortSpec::new(sort_field::ARTIST, false)
        ),
        default_sort(SortContext::ArtistAlbums)
    );
    assert_eq!(sort_list_of(SortContext::SearchSongs), SortList::Songs);
    assert_eq!(
        sort_list_from_name(sort_list_name(SortList::Playlists)),
        Some(SortList::Playlists)
    );
    assert_eq!(sort_list_of(SortContext::History), SortList::History);
    assert_eq!(
        sort_list_from_name(sort_list_name(SortList::History)),
        Some(SortList::History)
    );
    assert_eq!(sort_context_from_name("nothing"), None);
}

#[test]
fn every_field_of_a_song_context_sorts() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store.upsert_songs(&test_songs(), 1).expect("upsert");

    for context in [
        SortContext::Songs,
        SortContext::AlbumSongs,
        SortContext::PlaylistSongs,
    ] {
        for &field in sort_fields(context) {
            let q = query(LibraryEntity::Song, field, false);
            assert_eq!(store.fetch(&q, 0, 100).expect("fetch").len(), 5);
        }
    }
}

#[test]
fn sort_text_matches_qt_unicode_rules() {
    assert_eq!(sort_text("Émile"), "emile");
    assert_eq!(sort_text("Ärger"), "arger");
    assert_eq!(sort_text("Straße"), "straße");
    assert_eq!(sort_text("İstanbul"), "istanbul");
    assert_eq!(
        sort_text("가나다"),
        "\u{1100}\u{1161}\u{1102}\u{1161}\u{1103}\u{1161}"
    );
    assert_eq!(sort_text("e\u{0301}\u{0323}"), "e");
    assert_eq!(sort_text("Ångström"), "angstrom");
    assert_eq!(sort_text("Æsir"), "æsir");
    assert_eq!(sort_text("Œdipus"), "œdipus");
    assert_eq!(sort_text("ﬀ"), "ﬀ");
    assert_eq!(sort_text("\u{10400} Deseret"), "\u{10428} deseret");
    assert_eq!(sort_text("Daft\u{00A0}Punk"), "daft\u{00A0}punk");
    assert_eq!(sort_text("café naïve"), "cafe naive");
}
