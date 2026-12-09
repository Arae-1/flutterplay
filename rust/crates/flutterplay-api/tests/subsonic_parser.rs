// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_subsonicparser.cpp.

use flutterplay_api::JsonObject;
use flutterplay_api::{native_parser, subsonic_parser as parser};
use flutterplay_types::{ErrorKind, LyricCue, LyricLine, Song};
use serde_json::{Value, json};

fn object(text: &str) -> JsonObject {
    match serde_json::from_str::<Value>(text).expect("the test JSON is valid") {
        Value::Object(object) => object,
        other => panic!("not an object: {other}"),
    }
}

fn from_value(value: Value) -> JsonObject {
    match value {
        Value::Object(object) => object,
        other => panic!("not an object: {other}"),
    }
}

/// The answer of getArtistInfo2 with the given content.
fn with_info(content: Value) -> JsonObject {
    from_value(json!({ "artistInfo2": content }))
}

fn envelope(inner: &str) -> Vec<u8> {
    format!(r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1",{inner}}}}}"#).into_bytes()
}

fn line(start_ms: i64, text: &str) -> LyricLine {
    LyricLine {
        start_ms,
        text: text.to_owned(),
        cues: Vec::new(),
    }
}

fn cue(start_ms: i64, end_ms: i64, text: &str) -> LyricCue {
    LyricCue {
        start_ms,
        end_ms,
        text: text.to_owned(),
    }
}

#[test]
fn envelope_ok() {
    let result = parser::parse_envelope(&envelope(
        r#""type":"navidrome","serverVersion":"0.64.2","openSubsonic":true"#,
    ))
    .unwrap();
    let info = parser::parse_server_info(&result);
    assert_eq!(info.api_version, "1.16.1");
    assert_eq!(info.server_type, "navidrome");
    assert_eq!(info.server_version, "0.64.2");
    assert!(info.open_subsonic);
}

#[test]
fn envelope_errors() {
    let failed = |code: i32| {
        format!(
            r#"{{"subsonic-response":{{"status":"failed","version":"1.16.1","error":{{"code":{code},"message":"text"}}}}}}"#
        )
    };
    // The rows of envelopeErrors_data(): name, body, kind, code.
    let rows: Vec<(&str, String, ErrorKind, i32)> = vec![
        ("wrong credentials", failed(40), ErrorKind::Auth, 40),
        ("token not supported", failed(41), ErrorKind::Auth, 41),
        ("not found", failed(70), ErrorKind::Server, 70),
        ("no json", "<html>".to_owned(), ErrorKind::Parse, 0),
        ("json array", "[]".to_owned(), ErrorKind::Parse, 0),
        ("no envelope", "{}".to_owned(), ErrorKind::Parse, 0),
        (
            "unknown status",
            r#"{"subsonic-response":{"status":"maybe"}}"#.to_owned(),
            ErrorKind::Parse,
            0,
        ),
    ];
    for (name, body, kind, code) in rows {
        let error = parser::parse_envelope(body.as_bytes()).expect_err(name);
        assert_eq!(error.kind, kind, "{name}");
        assert_eq!(error.code, code, "{name}");
    }
}

#[test]
fn scan_status() {
    let result = parser::parse_scan_status(&object(
        r#"{"scanStatus":{"scanning":true,"count":12,"lastScan":"2026-11-01T10:00:00Z"}}"#,
    ))
    .unwrap();
    assert!(result.scanning);
    assert_eq!(result.count, 12);
    assert_eq!(result.last_scan, "2026-11-01T10:00:00Z");

    let without_date =
        parser::parse_scan_status(&object(r#"{"scanStatus":{"scanning":false,"count":0}}"#))
            .unwrap();
    assert!(without_date.last_scan.is_empty());
}

#[test]
fn artists_across_indexes() {
    let result = parser::parse_artists(&object(
        r#"{"artists":{"ignoredArticles":"The","index":[
            {"name":"A","artist":[{"id":"ar1","name":"Aha","albumCount":2,"coverArt":"ar-ar1","starred":"2026-01-02T03:04:05Z","userRating":4}]},
            {"name":"B","artist":[{"id":"ar2","name":"Beck","albumCount":1,"sortName":"beck"}]}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 2);
    let first = &result[0];
    assert_eq!(first.id, "ar1");
    assert_eq!(first.album_count, 2);
    assert_eq!(first.cover_art_id, "ar-ar1");
    assert!(first.is_starred());
    assert_eq!(first.rating, 4);
    assert!(!result[1].is_starred());
    assert_eq!(result[1].sort_name, "beck");
}

#[test]
fn empty_library_has_no_arrays() {
    assert!(
        parser::parse_artists(&object(r#"{"artists":{"index":[]}}"#))
            .unwrap()
            .is_empty()
    );
    assert!(
        parser::parse_album_list(&object(r#"{"albumList2":{}}"#))
            .unwrap()
            .is_empty()
    );
    assert!(
        parser::parse_genres(&object(r#"{"genres":{}}"#))
            .unwrap()
            .is_empty()
    );
    assert!(
        parser::parse_playlists(&object(r#"{"playlists":{}}"#))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn empty_answers_of_the_real_server_have_no_list_keys() {
    // The server leaves out the list when it has no item.
    let albums = parser::parse_album_list(&object(r#"{"albumList2":{}}"#)).unwrap();
    assert!(albums.is_empty());

    let starred = parser::parse_starred(&object(r#"{"starred2":{}}"#)).unwrap();
    assert!(starred.artists.is_empty());
    assert!(starred.albums.is_empty());
    assert!(starred.songs.is_empty());

    let playlist = parser::parse_playlist_detail(&object(
        r#"{"playlist":{"id":"p1","name":"Empty","owner":"ann","public":false,"songCount":0,"duration":0,"created":"2026-01-01T00:00:00Z","changed":"2026-01-01T00:00:00Z"}}"#,
    ))
    .unwrap();
    assert!(playlist.songs.is_empty());
    assert_eq!(playlist.playlist.updated_at, "2026-01-01T00:00:00Z");

    let artists = parser::parse_artists(&object(
        r#"{"artists":{"ignoredArticles":"The El La Los Las Le Les","index":[]}}"#,
    ))
    .unwrap();
    assert!(artists.is_empty());
}

#[test]
fn album_list_with_fractional_duration() {
    let albums = parser::parse_album_list(&object(
        r#"{"albumList2":{"album":[{"id":"al1","name":"A","duration":2512.5,"songCount":10}]}}"#,
    ))
    .unwrap();
    assert_eq!(albums[0].duration_ms, 2_512_500);
}

#[test]
fn missing_container_is_a_parse_error() {
    let error = parser::parse_album_list(&object(r#"{"other":{}}"#)).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Parse);
}

#[test]
fn album() {
    let album = parser::parse_album(&object(
        r#"{"id":"al1","name":"Blue","artist":"Aha","artistId":"ar1","year":1999,
            "genre":"Pop","songCount":10,"duration":2400,"coverArt":"al-al1","created":"2026-01-01T00:00:00Z"}"#,
    ));
    assert_eq!(album.id, "al1");
    assert_eq!(album.name, "Blue");
    assert_eq!(album.artist_name, "Aha");
    assert_eq!(album.year, 1999);
    assert_eq!(album.duration_ms, 2_400_000);
    assert_eq!(album.cover_art_id, "al-al1");
    assert!(!album.is_starred());
}

#[test]
fn album_name_falls_back_to_title() {
    assert_eq!(
        parser::parse_album(&object(r#"{"id":"x","title":"T"}"#)).name,
        "T"
    );
}

#[test]
fn numeric_ids_become_text() {
    assert_eq!(parser::parse_album(&object(r#"{"id":42}"#)).id, "42");
}

#[test]
fn song() {
    let song = parser::parse_song(&object(
        r#"{"id":"s1","title":"One","albumId":"al1","album":"Blue","artistId":"ar1","artist":"Aha",
            "track":3,"discNumber":2,"duration":185,"year":1999,"genre":"Pop","suffix":"flac","bitRate":900,"size":123456,"path":"a/b.flac",
            "coverArt":"mf-s1","starred":"2026-02-02T00:00:00Z","userRating":5,"playCount":7,
            "replayGain":{"trackGain":-6.5,"albumGain":-7.0,"trackPeak":0.98,"baseGain":1.5,"fallbackGain":-8.1}}"#,
    ));
    assert_eq!(song.id, "s1");
    assert_eq!(song.album_name, "Blue");
    assert_eq!(song.track_number, 3);
    assert_eq!(song.disc_number, 2);
    assert_eq!(song.duration_ms, 185_000);
    assert_eq!(song.bit_rate, 900);
    assert_eq!(song.size, 123_456);
    assert!(song.is_starred());
    assert_eq!(song.rating, 5);
    assert_eq!(song.play_count, 7);
    assert_eq!(song.replay_gain_track_gain, -6.5);
    assert_eq!(song.replay_gain_album_gain, -7.0);
    assert_eq!(song.replay_gain_track_peak, 0.98);
    assert!(song.replay_gain_album_peak.is_nan());
    assert_eq!(song.replay_gain_base_gain, 1.5);
    assert_eq!(song.replay_gain_fallback_gain, -8.1);
}

#[test]
fn song_without_replay_gain() {
    let song = parser::parse_song(&object(r#"{"id":"s1"}"#));
    assert!(song.replay_gain_track_gain.is_nan());
    assert!(song.replay_gain_base_gain.is_nan());
    assert!(song.replay_gain_fallback_gain.is_nan());
}

#[test]
fn album_detail_has_songs() {
    let result = parser::parse_album_detail(&object(r#"{"album":{"id":"al1","name":"Blue","song":[{"id":"s1","title":"One"},{"id":"s2","title":"Two"}]}}"#)).unwrap();
    assert_eq!(result.album.id, "al1");
    assert_eq!(result.songs.len(), 2);
    assert_eq!(result.songs[1].title, "Two");
}

#[test]
fn artist_detail_has_albums() {
    let result = parser::parse_artist_detail(&object(r#"{"artist":{"id":"ar1","name":"Miles","album":[{"id":"al1","name":"Blue"},{"id":"al2","name":"Kind"}]}}"#)).unwrap();
    assert_eq!(result.artist.id, "ar1");
    assert_eq!(result.artist.name, "Miles");
    assert_eq!(result.albums.len(), 2);
    assert_eq!(result.albums[1].name, "Kind");
}

#[test]
fn genres() {
    let result = parser::parse_genres(&object(
        r#"{"genres":{"genre":[{"value":"Pop","songCount":5,"albumCount":2}]}}"#,
    ))
    .unwrap();
    assert_eq!(result[0].name, "Pop");
    assert_eq!(result[0].song_count, 5);
    assert_eq!(result[0].album_count, 2);
}

#[test]
fn playlists() {
    let list = parser::parse_playlists(&object(
        r#"{"playlists":{"playlist":[{"id":"p1","name":"Mix","owner":"ann","public":true,"songCount":2,"duration":300,"changed":"2026-03-03T00:00:00Z"}]}}"#,
    ))
    .unwrap();
    let playlist = &list[0];
    assert_eq!(playlist.owner, "ann");
    assert!(playlist.is_public);
    assert_eq!(playlist.duration_ms, 300_000);

    let detail = parser::parse_playlist_detail(&object(
        r#"{"playlist":{"id":"p1","name":"Mix","entry":[{"id":"s1"},{"id":"s2"},{"id":"s1"}]}}"#,
    ))
    .unwrap();
    assert_eq!(detail.songs.len(), 3);

    let created = parser::parse_create_playlist(&object(
        r#"{"playlist":{"id":"p9","name":"New","entry":[{"id":"s1"}]}}"#,
    ))
    .unwrap();
    assert_eq!(created.playlist.id, "p9");
    assert_eq!(created.playlist.name, "New");
    assert_eq!(created.songs.len(), 1);

    let created_empty_body = parser::parse_create_playlist(&object("{}")).unwrap();
    assert!(created_empty_body.playlist.id.is_empty());
    assert!(created_empty_body.songs.is_empty());
}

#[test]
fn starred() {
    let result = parser::parse_starred(&object(
        r#"{"starred2":{"artist":[{"id":"ar1"}],"song":[{"id":"s1"},{"id":"s2"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.artists.len(), 1);
    assert_eq!(result.albums.len(), 0);
    assert_eq!(result.songs.len(), 2);
}

#[test]
fn search_results() {
    let result = parser::parse_search_results(&object(
        r#"{"searchResult3":{"artist":[{"id":"ar1"}],"album":[{"id":"al1"},{"id":"al2"}],"song":[{"id":"s1"},{"id":"s2"},{"id":"s3"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.artists.len(), 1);
    assert_eq!(result.albums.len(), 2);
    assert_eq!(result.songs.len(), 3);
}

#[test]
fn search_without_matches_is_empty() {
    let result = parser::parse_search_results(&object(r#"{"searchResult3":{}}"#)).unwrap();
    assert!(result.artists.is_empty());
    assert!(result.albums.is_empty());
    assert!(result.songs.is_empty());
    assert!(parser::parse_search_results(&object("{}")).is_err());
}

fn json_object(fields: &[(&str, &str)]) -> serde_json::Map<String, Value> {
    fields
        .iter()
        .map(|(key, value)| ((*key).to_owned(), Value::String((*value).to_owned())))
        .collect()
}

#[test]
fn parses_artist_info() {
    let biography = "A band &amp; more. <a href=\"https://www.last.fm/music/Band\" rel=\"nofollow\">Read more on Last.fm</a>";
    let similar = json!([
        {"id": "ar2", "name": "Two", "coverArt": "ar-ar2"},
        {"id": "-1", "name": "Not in the library"},
        {"name": "No id"},
        {"id": "ar5", "name": "Five"},
    ]);
    let mut content = json_object(&[
        ("musicBrainzId", "5B11F4CE-A62D-471E-81FC-A69A8278C7DA"),
        ("lastFmUrl", "https://www.last.fm/music/Band"),
        ("smallImageUrl", "https://image.example.invalid/s.jpg"),
    ]);
    content.insert("biography".to_owned(), json!(biography));
    content.insert("similarArtist".to_owned(), similar);
    let info = parser::parse_artist_info(&with_info(Value::Object(content))).unwrap();
    assert_eq!(info.biography, "A band & more. Read more on Last.fm");
    assert_eq!(info.last_fm_url, "https://www.last.fm/music/Band");
    assert_eq!(info.musicbrainz_id, "5b11f4ce-a62d-471e-81fc-a69a8278c7da");
    assert_eq!(
        info.musicbrainz_url(),
        "https://musicbrainz.org/artist/5b11f4ce-a62d-471e-81fc-a69a8278c7da"
    );
    // The artist with the id "-1" and the artist with no id are left out. The rest keep their order.
    assert_eq!(info.similar_artists.len(), 2);
    assert_eq!(info.similar_artists[0].id, "ar2");
    assert_eq!(info.similar_artists[0].cover_art_id, "ar-ar2");
    assert_eq!(info.similar_artists[1].id, "ar5");
    assert!(!info.is_empty());
}

#[test]
fn artist_info_leaves_out_links_that_are_not_safe() {
    let last_fm_of = |address: &str| {
        parser::parse_artist_info(&with_info(Value::Object(json_object(&[(
            "lastFmUrl",
            address,
        )]))))
        .unwrap()
        .last_fm_url
    };
    assert!(last_fm_of("javascript:void").is_empty());
    assert!(last_fm_of("file:///etc/passwd").is_empty());
    assert!(last_fm_of("https://").is_empty());
    assert!(last_fm_of("not an address").is_empty());
    assert_eq!(
        last_fm_of("http://www.last.fm/music/X"),
        "http://www.last.fm/music/X"
    );

    let id_of = |id: &str| {
        parser::parse_artist_info(&with_info(Value::Object(json_object(&[(
            "musicBrainzId",
            id,
        )]))))
        .unwrap()
    };
    assert!(id_of("../../etc/passwd").musicbrainz_id.is_empty());
    assert!(id_of("../../etc/passwd").musicbrainz_url().is_empty());
    assert!(
        id_of("5b11f4ce-a62d-471e-81fc-a69a8278c7da/extra")
            .musicbrainz_id
            .is_empty()
    );
    assert!(
        !id_of("5b11f4ce-a62d-471e-81fc-a69a8278c7da")
            .musicbrainz_id
            .is_empty()
    );
}

#[test]
fn artist_info_of_a_server_without_external_sources_is_empty() {
    let info = parser::parse_artist_info(&with_info(json!({}))).unwrap();
    assert!(info.is_empty());
    // An answer without the element is an error.
    assert!(parser::parse_artist_info(&JsonObject::new()).is_err());
}

#[test]
fn parses_similar_and_random_songs() {
    let similar = parser::parse_similar_songs(&object(
        r#"{"similarSongs2":{"song":[{"id":"s1","userRating":4,"playCount":9}]}}"#,
    ))
    .unwrap();
    assert_eq!(similar.len(), 1);
    assert_eq!(similar[0].rating, 4);
    assert_eq!(similar[0].play_count, 9);
    // Navidrome answers an empty element when it has nothing similar.
    let none = parser::parse_similar_songs(&object(r#"{"similarSongs2":{}}"#)).unwrap();
    assert!(none.is_empty());
    assert!(parser::parse_similar_songs(&object("{}")).is_err());
    let random = parser::parse_random_songs(&object(
        r#"{"randomSongs":{"song":[{"id":"s1"},{"id":"s2"}]}}"#,
    ))
    .unwrap();
    assert_eq!(random.len(), 2);
    assert!(parser::parse_random_songs(&object(r#"{"similarSongs2":{}}"#)).is_err());
}

#[test]
fn parses_one_song() {
    let song =
        parser::parse_song_response(&object(r#"{"song":{"id":"s1","title":"T","artist":"A"}}"#))
            .unwrap();
    assert_eq!(song.id, "s1");
    assert_eq!(song.title, "T");
    assert_eq!(song.artist_name, "A");
    assert!(parser::parse_song_response(&object("{}")).is_err());
}

#[test]
fn native_song() {
    let song = native_parser::parse_song(&object(
        r#"{"id":"s1","title":"One","album":"Blue","albumId":"al1","artist":"Aha","artistId":"ar1",
            "trackNumber":4,"discNumber":1,"duration":185.4,"year":1999,"genre":"Pop","suffix":"mp3","bitRate":320,"size":999,"path":"p.mp3",
            "starred":true,"starredAt":"2026-04-04T00:00:00Z","rating":3,"playCount":2,"rgTrackGain":-5.5,"rgAlbumGain":null}"#,
    ));
    assert_eq!(song.album_id, "al1");
    assert_eq!(song.track_number, 4);
    assert_eq!(song.duration_ms, 185_400);
    assert!(song.is_starred());
    assert_eq!(song.rating, 3);
    assert_eq!(song.replay_gain_track_gain, -5.5);
    assert!(song.replay_gain_album_gain.is_nan());
    assert!(song.cover_art_id.is_empty());
}

#[test]
fn native_song_has_the_update_time_and_the_open_subsonic_song_has_none() {
    let native = native_parser::parse_song(&object(
        r#"{"id":"s1","updatedAt":"2026-05-06T07:08:09.5Z"}"#,
    ));
    assert_eq!(native.updated_at, "2026-05-06T07:08:09.5Z");
    assert!(
        native_parser::parse_song(&object(r#"{"id":"s1"}"#))
            .updated_at
            .is_empty()
    );
    // The field "created" of an OpenSubsonic song is not the update time of the file.
    let song = parser::parse_song_response(&object(
        r#"{"song":{"id":"s1","created":"2026-05-06T07:08:09Z"}}"#,
    ))
    .unwrap();
    assert!(song.updated_at.is_empty());
}

#[test]
fn native_song_of_the_real_server() {
    // A real record: a fractional duration, and no starredAt, rating, or playCount.
    let song = native_parser::parse_song(&object(
        r#"{"id":"s1","title":"One","album":"Blue","albumId":"al1","artist":"Aha","artistId":"ar1",
            "trackNumber":4,"discNumber":1,"duration":185.43999694,"year":1999,"genre":"","suffix":"flac","bitRate":900,"size":999,"path":"p.flac",
            "missing":false}"#,
    ));
    assert_eq!(song.duration_ms, 185_440);
    assert!(song.genre.is_empty());
    assert!(song.starred_at.is_empty());
    assert!(!song.is_starred());
    assert_eq!(song.rating, 0);
    assert_eq!(song.play_count, 0);
}

#[test]
fn native_song_with_null_fields() {
    let song = native_parser::parse_song(&object(
        r#"{"id":"s1","genre":null,"starredAt":null,"rating":null,"playCount":null}"#,
    ));
    assert!(song.genre.is_empty());
    assert!(!song.is_starred());
    assert_eq!(song.rating, 0);
    assert_eq!(song.play_count, 0);
}

#[test]
fn native_song_not_starred() {
    assert!(!native_parser::parse_song(&object(r#"{"id":"s1"}"#)).is_starred());
}

#[test]
fn capabilities_from_extensions() {
    let both = parser::parse_capabilities(&object(
        r#"{"openSubsonicExtensions":[{"name":"songLyrics","versions":[1,2]},{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]}]}"#,
    ))
    .unwrap();
    assert!(both.index_based_queue);
    assert!(both.form_post);
    assert!(both.song_lyrics);

    let none = parser::parse_capabilities(&object(
        r#"{"openSubsonicExtensions":[{"name":"songLyrics","versions":[1]}]}"#,
    ))
    .unwrap();
    assert!(!none.index_based_queue);
    assert!(!none.form_post);

    assert!(!parser::parse_capabilities(&object("{}")).unwrap().form_post);
    assert!(
        !parser::parse_capabilities(&object("{}"))
            .unwrap()
            .song_lyrics
    );
}

#[test]
fn lyrics_list_with_synced_and_unsynced_sets() {
    let result = parser::parse_lyrics_list(&object(
        r#"{"lyricsList":{"structuredLyrics":[
            {"lang":"eng","offset":-100,"synced":true,"line":[{"start":3001,"value":"B"},{"start":0,"value":"A"}]},
            {"lang":"und","synced":false,"line":[{"value":"One"},{"value":""}]}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 2);
    let synced = &result[0];
    assert!(synced.synced);
    assert_eq!(synced.offset_ms, -100);
    // A negative offset makes the lines appear later. The lines are sorted.
    assert_eq!(synced.lines, vec![line(100, "A"), line(3_101, "B")]);
    let plain = &result[1];
    assert!(!plain.synced);
    assert_eq!(plain.lines, vec![line(0, "One"), line(0, "")]);
}

#[test]
fn lyrics_list_reads_kind_and_handles_none() {
    let result = parser::parse_lyrics_list(&object(
        r#"{"lyricsList":{"structuredLyrics":[
            {"kind":"translation","lang":"eng","synced":false,"line":[{"value":"X"}]},
            {"kind":"main","lang":"ko","synced":false,"line":[{"value":"Y"}]}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].kind, "translation");
    assert_eq!(result[0].lines[0].text, "X");
    assert_eq!(result[1].kind, "main");
    assert_eq!(result[1].lines[0].text, "Y");

    assert!(
        parser::parse_lyrics_list(&object(r#"{"lyricsList":{}}"#))
            .unwrap()
            .is_empty()
    );
    assert!(parser::parse_lyrics_list(&object("{}")).unwrap().is_empty());
}

#[test]
fn lyrics_list_prefers_cue_line_and_applies_offset_and_missing_end() {
    let result = parser::parse_lyrics_list(&object(
        r#"{"lyricsList":{"structuredLyrics":[
            {"kind":"main","lang":"eng","offset":500,"synced":true,
             "line":[{"start":1000,"value":"Ignored"}],
             "cueLine":[
                {"start":400,"end":2500,"cue":[
                    {"start":400,"value":"Hello "},
                    {"start":1200,"end":2100,"value":"world"}
                ]},
                {"start":3000,"cue":[
                    {"start":3000,"value":"Next"}
                ]}
             ]},
            {"kind":"main","lang":"eng","synced":true,
             "cueLine":[],
             "line":[{"start":1000,"value":"Fallback"}]}
        ]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 2);

    let enhanced = &result[0];
    assert_eq!(enhanced.kind, "main");
    assert_eq!(enhanced.lines.len(), 2);

    let first = &enhanced.lines[0];
    // 400 - 500 clamps to 0.
    assert_eq!(first.start_ms, 0);
    assert_eq!(first.text, "Hello world");
    assert_eq!(first.cues.len(), 2);
    // Missing endMs of cue 0 comes from cue 1 startMs (1200 - 500 = 700).
    assert_eq!(first.cues[0], cue(0, 700, "Hello "));
    assert_eq!(first.cues[1], cue(700, 1600, "world"));

    // Missing endMs of a cue without a line end stays 0.
    // Cue 1 of the first line has no explicit end. It uses the line end (2500 - 500 = 2000).
    let second = &enhanced.lines[1];
    assert_eq!(second.start_ms, 2500);
    assert_eq!(second.text, "Next");
    assert_eq!(second.cues, vec![cue(2500, 0, "Next")]);

    let fallback = &result[1];
    assert_eq!(fallback.lines.len(), 1);
    assert_eq!(fallback.lines[0].text, "Fallback");
    assert!(fallback.lines[0].cues.is_empty());
}

#[test]
fn lyrics_list_fills_last_cue_end_from_line_end() {
    let result = parser::parse_lyrics_list(&object(
        r#"{"lyricsList":{"structuredLyrics":[
            {"synced":true,"cueLine":[
                {"start":1000,"end":2400,"cue":[
                    {"start":1000,"value":"One "},
                    {"start":1500,"value":"two"}
                ]}
            ]}
        ]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 1);
    let cues = &result[0].lines[0].cues;
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0], cue(1000, 1500, "One "));
    assert_eq!(cues[1], cue(1500, 2400, "two"));
}

#[test]
fn old_lyrics_reply() {
    assert_eq!(
        parser::parse_lyrics(&object(
            r#"{"lyrics":{"artist":"A","title":"T","value":"Line 1\nLine 2"}}"#
        ))
        .unwrap(),
        "Line 1\nLine 2"
    );
    assert!(
        parser::parse_lyrics(&object(r#"{"lyrics":{}}"#))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn play_queue_finds_the_current_song_by_id() {
    let queue = parser::parse_play_queue(&object(
        r#"{"playQueue":{"current":"b","position":12345,"username":"ann","changed":"2026-11-05T01:02:03.4Z","changedBy":"other","entry":[{"id":"a","title":"A","duration":100},{"id":"b","title":"B"},{"id":"c"}]}}"#,
    ))
    .unwrap();
    assert_eq!(queue.songs.len(), 3);
    assert_eq!(queue.current_index, 1);
    assert_eq!(queue.position_ms, 12345);
    assert_eq!(queue.changed_by, "other");
    assert_eq!(queue.changed, "2026-11-05T01:02:03.4Z");
    assert_eq!(queue.songs[0].duration_ms, 100_000);
}

#[test]
fn play_queue_with_duplicate_songs_uses_the_first_match() {
    let result = parser::parse_play_queue(&object(
        r#"{"playQueue":{"current":"a","entry":[{"id":"x"},{"id":"a"},{"id":"a"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.current_index, 1);
}

#[test]
fn play_queue_with_unknown_current_song_starts_at_the_first_song() {
    let result = parser::parse_play_queue(&object(
        r#"{"playQueue":{"current":"gone","entry":[{"id":"x"},{"id":"y"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.current_index, 0);
}

#[test]
fn empty_play_queue() {
    // The server sends only the user name when it stores no queue.
    let classic = parser::parse_play_queue(&object(r#"{"playQueue":{"username":"ann"}}"#)).unwrap();
    assert!(classic.songs.is_empty());
    assert_eq!(classic.current_index, -1);
    assert_eq!(classic.position_ms, 0);
    let by_index =
        parser::parse_play_queue_by_index(&object(r#"{"playQueueByIndex":{"username":"ann"}}"#))
            .unwrap();
    assert_eq!(by_index.current_index, -1);
}

#[test]
fn play_queue_by_index_keeps_the_index_of_duplicates() {
    let result = parser::parse_play_queue_by_index(&object(
        r#"{"playQueueByIndex":{"currentIndex":2,"position":500,"changedBy":"flutterplay","entry":[{"id":"a"},{"id":"b"},{"id":"a"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.current_index, 2);
    assert_eq!(result.position_ms, 500);
    assert_eq!(result.changed_by, "flutterplay");
}

#[test]
fn play_queue_by_index_outside_the_queue_starts_at_the_first_song() {
    let result = parser::parse_play_queue_by_index(&object(
        r#"{"playQueueByIndex":{"currentIndex":9,"entry":[{"id":"a"}]}}"#,
    ))
    .unwrap();
    assert_eq!(result.current_index, 0);
}

#[test]
fn play_queue_without_the_element_is_a_parse_error() {
    assert_eq!(
        parser::parse_play_queue(&object("{}")).unwrap_err().kind,
        ErrorKind::Parse
    );
    assert_eq!(
        parser::parse_play_queue_by_index(&object(r#"{"playQueue":{}}"#))
            .unwrap_err()
            .kind,
        ErrorKind::Parse
    );
}

#[test]
fn bookmarks_parse_entry_and_song_fallback() {
    let result = parser::parse_bookmarks(&object(
        r#"{"bookmarks":{"bookmark":[
                {"position":45000,"username":"ann","comment":"Good part","created":"2026-11-19T08:00:00Z","changed":"2026-11-19T09:00:00Z","entry":{"id":"s1","title":"One","duration":180}},
                {"position":12000,"username":"ann","song":{"id":"s2","title":"Two"}}
            ]}}"#,
    ))
    .unwrap();
    assert_eq!(result.len(), 2);

    let first = &result[0];
    assert_eq!(first.entry.id, "s1");
    assert_eq!(first.entry.title, "One");
    assert_eq!(first.entry.duration_ms, 180_000);
    assert_eq!(first.position_ms, 45_000);
    assert_eq!(first.comment, "Good part");
    assert_eq!(first.username, "ann");
    assert_eq!(first.created_at, "2026-11-19T08:00:00Z");
    assert_eq!(first.changed_at, "2026-11-19T09:00:00Z");

    let second = &result[1];
    assert_eq!(second.entry.id, "s2");
    assert_eq!(second.entry.title, "Two");
    assert_eq!(second.position_ms, 12_000);
    assert!(second.comment.is_empty());
}

#[test]
fn empty_bookmarks_and_missing_element() {
    let empty = parser::parse_bookmarks(&object(r#"{"bookmarks":{}}"#)).unwrap();
    assert!(empty.is_empty());

    let missing = parser::parse_bookmarks(&object("{}")).unwrap_err();
    assert_eq!(missing.kind, ErrorKind::Parse);
}

#[test]
fn internet_radio_stations_parse_fields_and_homepage_fallback() {
    let result = parser::parse_internet_radio_stations(&object(
        "{\"internetRadioStations\":{\"internetRadioStation\":[\
         {\"id\":\"r1\",\"name\":\"Station One\",\"streamUrl\":\"https://radio.example/stream\",\"homePageUrl\":\"https://radio.example\",\"coverArt\":\"rc1\"},\
         {\"id\":\"r2\",\"name\":\"Station Two\",\"streamUrl\":\"http://radio2.example:8000/live\",\"homepageUrl\":\"http://radio2.example\"}\
         ]}}",
    ))
    .unwrap();
    assert_eq!(result.len(), 2);

    let first = &result[0];
    assert_eq!(first.id, "r1");
    assert_eq!(first.name, "Station One");
    assert_eq!(first.stream_url, "https://radio.example/stream");
    assert_eq!(first.home_page_url, "https://radio.example");
    assert_eq!(first.cover_art_id, "rc1");

    let second = &result[1];
    assert_eq!(second.id, "r2");
    assert_eq!(second.name, "Station Two");
    assert_eq!(second.stream_url, "http://radio2.example:8000/live");
    assert_eq!(second.home_page_url, "http://radio2.example");
    assert!(second.cover_art_id.is_empty());

    let empty =
        parser::parse_internet_radio_stations(&object(r#"{"internetRadioStations":{}}"#)).unwrap();
    assert!(empty.is_empty());

    let missing = parser::parse_internet_radio_stations(&object("{}")).unwrap_err();
    assert_eq!(missing.kind, ErrorKind::Parse);
}

#[test]
fn radio_song_flag_and_cover_art_key() {
    let library_song = Song {
        id: "s1".to_owned(),
        ..Song::default()
    };
    assert!(!library_song.is_radio());
    assert_eq!(library_song.cover_art_key(), "s1");

    let mut radio_song = Song {
        id: "r1".to_owned(),
        stream_url: "https://radio.example/stream".to_owned(),
        ..Song::default()
    };
    assert!(radio_song.is_radio());
    assert!(radio_song.cover_art_key().is_empty());
    radio_song.cover_art_id = "rc1".to_owned();
    assert_eq!(radio_song.cover_art_key(), "rc1");
}
