// SPDX-License-Identifier: GPL-3.0-or-later
//! Parse the JSON answers of the Subsonic API.
//! The functions take the object inside "subsonic-response" unless the name says otherwise.

use flutterplay_types::{
    Album, AlbumDetail, ApiError, ApiResult, Artist, ArtistDetail, ArtistInfo, Bookmark, ErrorKind,
    Genre, InternetRadioStation, LyricCue, LyricLine, Playlist, PlaylistDetail, ScanStatus,
    SearchResults, ServerCapabilities, ServerInfo, ServerPlayQueue, Song, StarredItems,
    StructuredLyrics,
};
use serde_json::Value;
use url::Url;

use crate::htmltext::plain_text_from_html;
use crate::json::{self, Object};
use crate::redaction::redact_text;

// Error codes of the Subsonic API for a wrong user name or password.
const ERROR_WRONG_CREDENTIALS: i32 = 40;
const ERROR_TOKEN_AUTH_NOT_SUPPORTED: i32 = 41;

/// Some servers send numbers where the specification has a string. Accept both.
fn text(object: &Object, key: &str) -> String {
    let value = json::get(object, key);
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    if value.is_number() {
        return json::integer(value).to_string();
    }
    String::new()
}

fn first_text(object: &Object, keys: &[&str]) -> String {
    keys.iter()
        .map(|key| text(object, key))
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn seconds_to_ms(object: &Object, key: &str) -> i64 {
    (json::double(json::get(object, key)) * 1000.0 + 0.5) as i64
}

fn int(object: &Object, key: &str) -> i32 {
    json::int(json::get(object, key))
}

fn integer(object: &Object, key: &str) -> i64 {
    json::integer(json::get(object, key))
}

fn parse_error(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::Parse, detail, 0)
}

fn require_object<'a>(response: &'a Object, key: &str) -> ApiResult<&'a Object> {
    json::object(json::get(response, key))
        .ok_or_else(|| parse_error(format!("The answer has no \"{key}\" element.")))
}

fn parse_array<T>(parent: &Object, key: &str, parser: fn(&Object) -> T) -> Vec<T> {
    json::array(json::get(parent, key))
        .iter()
        .filter_map(json::object)
        .map(parser)
        .collect()
}

/// Check the envelope of an answer. Return the "subsonic-response" object when its status is "ok".
/// Return a Server error (or an Auth error for the codes 40 and 41) when the status is "failed".
pub fn parse_envelope(body: &[u8]) -> ApiResult<Object> {
    let document = match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(document)) => document,
        Ok(_) => {
            return Err(parse_error(
                "The answer is not a JSON object (no error occurred).",
            ));
        }
        Err(error) => {
            return Err(parse_error(format!(
                "The answer is not a JSON object ({error})."
            )));
        }
    };
    let Some(response) = json::object(json::get(&document, "subsonic-response")) else {
        return Err(parse_error(
            "The answer has no \"subsonic-response\" element.",
        ));
    };
    let status = json::string(json::get(response, "status"));
    if status == "ok" {
        return Ok(response.clone());
    }
    if status != "failed" {
        return Err(parse_error(format!(
            "The status of the answer is \"{status}\"."
        )));
    }
    let error = json::object_or_empty(json::get(response, "error"));
    let code = int(error, "code");
    let message = json::string(json::get(error, "message"));
    let is_auth_error = code == ERROR_WRONG_CREDENTIALS || code == ERROR_TOKEN_AUTH_NOT_SUPPORTED;
    Err(ApiError::new(
        if is_auth_error {
            ErrorKind::Auth
        } else {
            ErrorKind::Server
        },
        redact_text(&message),
        code,
    ))
}

pub fn parse_server_info(response: &Object) -> ServerInfo {
    ServerInfo {
        api_version: json::string(json::get(response, "version")),
        server_type: json::string(json::get(response, "type")),
        server_version: json::string(json::get(response, "serverVersion")),
        open_subsonic: json::boolean(json::get(response, "openSubsonic")),
    }
}

pub fn parse_scan_status(response: &Object) -> ApiResult<ScanStatus> {
    let object = require_object(response, "scanStatus")?;
    Ok(ScanStatus {
        scanning: json::boolean(json::get(object, "scanning")),
        count: integer(object, "count"),
        last_scan: text(object, "lastScan"),
    })
}

pub fn parse_artist(object: &Object) -> Artist {
    Artist {
        id: text(object, "id"),
        name: text(object, "name"),
        sort_name: text(object, "sortName"),
        album_count: int(object, "albumCount"),
        cover_art_id: text(object, "coverArt"),
        starred_at: text(object, "starred"),
        rating: int(object, "userRating"),
    }
}

pub fn parse_album(object: &Object) -> Album {
    Album {
        id: text(object, "id"),
        name: first_text(object, &["name", "album", "title"]),
        sort_name: text(object, "sortName"),
        artist_id: text(object, "artistId"),
        artist_name: text(object, "artist"),
        year: int(object, "year"),
        genre: text(object, "genre"),
        song_count: int(object, "songCount"),
        duration_ms: seconds_to_ms(object, "duration"),
        cover_art_id: text(object, "coverArt"),
        created_at: text(object, "created"),
        starred_at: text(object, "starred"),
        rating: int(object, "userRating"),
    }
}

pub fn parse_song(object: &Object) -> Song {
    let gain = json::object_or_empty(json::get(object, "replayGain"));
    let optional_number =
        |key: &str| json::optional_double(json::get(gain, key)).unwrap_or(f64::NAN);
    Song {
        id: text(object, "id"),
        title: text(object, "title"),
        album_id: text(object, "albumId"),
        album_name: text(object, "album"),
        artist_id: text(object, "artistId"),
        artist_name: text(object, "artist"),
        track_number: int(object, "track"),
        disc_number: int(object, "discNumber"),
        duration_ms: seconds_to_ms(object, "duration"),
        year: int(object, "year"),
        genre: text(object, "genre"),
        suffix: text(object, "suffix"),
        bit_rate: int(object, "bitRate"),
        size: integer(object, "size"),
        path: text(object, "path"),
        cover_art_id: text(object, "coverArt"),
        starred_at: text(object, "starred"),
        rating: int(object, "userRating"),
        play_count: integer(object, "playCount"),
        replay_gain_track_gain: optional_number("trackGain"),
        replay_gain_album_gain: optional_number("albumGain"),
        replay_gain_track_peak: optional_number("trackPeak"),
        replay_gain_album_peak: optional_number("albumPeak"),
        replay_gain_base_gain: optional_number("baseGain"),
        replay_gain_fallback_gain: optional_number("fallbackGain"),
        ..Song::default()
    }
}

pub fn parse_playlist(object: &Object) -> Playlist {
    Playlist {
        id: text(object, "id"),
        name: text(object, "name"),
        owner: text(object, "owner"),
        is_public: json::boolean(json::get(object, "public")),
        song_count: int(object, "songCount"),
        duration_ms: seconds_to_ms(object, "duration"),
        updated_at: text(object, "changed"),
        cover_art_id: text(object, "coverArt"),
        ..Playlist::default()
    }
}

pub fn parse_artists(response: &Object) -> ApiResult<Vec<Artist>> {
    let artists = require_object(response, "artists")?;
    let mut result = Vec::new();
    for index in json::array(json::get(artists, "index")) {
        result.extend(parse_array(
            json::object_or_empty(index),
            "artist",
            parse_artist,
        ));
    }
    Ok(result)
}

pub fn parse_album_list(response: &Object) -> ApiResult<Vec<Album>> {
    let list = require_object(response, "albumList2")?;
    Ok(parse_array(list, "album", parse_album))
}

pub fn parse_album_detail(response: &Object) -> ApiResult<AlbumDetail> {
    let object = require_object(response, "album")?;
    Ok(AlbumDetail {
        album: parse_album(object),
        songs: parse_array(object, "song", parse_song),
    })
}

pub fn parse_artist_detail(response: &Object) -> ApiResult<ArtistDetail> {
    let object = require_object(response, "artist")?;
    Ok(ArtistDetail {
        artist: parse_artist(object),
        albums: parse_array(object, "album", parse_album),
    })
}

pub fn parse_genres(response: &Object) -> ApiResult<Vec<Genre>> {
    let genres = require_object(response, "genres")?;
    Ok(parse_array(genres, "genre", |object| Genre {
        name: text(object, "value"),
        song_count: int(object, "songCount"),
        album_count: int(object, "albumCount"),
    }))
}

pub fn parse_playlists(response: &Object) -> ApiResult<Vec<Playlist>> {
    let playlists = require_object(response, "playlists")?;
    Ok(parse_array(playlists, "playlist", parse_playlist))
}

pub fn parse_playlist_detail(response: &Object) -> ApiResult<PlaylistDetail> {
    let object = require_object(response, "playlist")?;
    Ok(PlaylistDetail {
        playlist: parse_playlist(object),
        songs: parse_array(object, "entry", parse_song),
    })
}

/// The reply of createPlaylist. Return an empty `PlaylistDetail` when the answer has no "playlist" object.
pub fn parse_create_playlist(response: &Object) -> ApiResult<PlaylistDetail> {
    if json::get(response, "playlist").is_object() {
        return parse_playlist_detail(response);
    }
    Ok(PlaylistDetail::default())
}

pub fn parse_starred(response: &Object) -> ApiResult<StarredItems> {
    let starred = require_object(response, "starred2")?;
    Ok(StarredItems {
        artists: parse_array(starred, "artist", parse_artist),
        albums: parse_array(starred, "album", parse_album),
        songs: parse_array(starred, "song", parse_song),
    })
}

/// The reply of getSimilarSongs2. The list is empty when the server has no similar songs.
pub fn parse_similar_songs(response: &Object) -> ApiResult<Vec<Song>> {
    let similar = require_object(response, "similarSongs2")?;
    Ok(parse_array(similar, "song", parse_song))
}

/// A Last.fm address that the user can open. It has the scheme http or https, and a host.
/// The text is the address in the form that `QUrl` writes. No "/" is added to an address without a path.
fn checked_web_address(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    let mut text = url.to_string();
    // The `url` crate writes the path "/" for an address with no path. `QUrl` does not.
    let after_scheme = address.find("://").map(|position| position + 3);
    let has_path = after_scheme.is_none_or(|start| {
        address[start..]
            .find(['/', '?', '#'])
            .is_some_and(|end| address[start + end..].starts_with('/'))
    });
    if !has_path {
        let authority_start = text.find("://")? + 3;
        let slash = authority_start + text[authority_start..].find('/')?;
        text.remove(slash);
    }
    Some(text)
}

/// True for a UUID in the text form: 8-4-4-4-12 hexadecimal digits.
fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(group, length)| {
            group.len() == length && group.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

/// The reply of getArtistInfo2. The biography is plain text.
/// An address that is not http or https is left out. A MusicBrainz id that is not a UUID is left out.
/// A similar artist with no id is left out.
/// A similar artist with the id "-1" is left out too. Navidrome gives that id to an artist that its library does not have.
pub fn parse_artist_info(response: &Object) -> ApiResult<ArtistInfo> {
    let object = require_object(response, "artistInfo2")?;
    let mut info = ArtistInfo {
        biography: plain_text_from_html(&text(object, "biography")),
        ..ArtistInfo::default()
    };

    // The server sends these two values, and the user can open them. Only an address of a web page and a real id pass.
    if let Some(address) = checked_web_address(text(object, "lastFmUrl").trim()) {
        info.last_fm_url = address;
    }
    let musicbrainz_id = text(object, "musicBrainzId");
    let musicbrainz_id = musicbrainz_id.trim();
    if is_uuid(musicbrainz_id) {
        info.musicbrainz_id = musicbrainz_id.to_lowercase();
    }

    info.similar_artists = parse_array(object, "similarArtist", parse_artist)
        .into_iter()
        .filter(|artist| !artist.id.is_empty() && artist.id != "-1")
        .collect();
    Ok(info)
}

/// The reply of getSong.
pub fn parse_song_response(response: &Object) -> ApiResult<Song> {
    Ok(parse_song(require_object(response, "song")?))
}

/// The reply of getRandomSongs.
pub fn parse_random_songs(response: &Object) -> ApiResult<Vec<Song>> {
    let random = require_object(response, "randomSongs")?;
    Ok(parse_array(random, "song", parse_song))
}

/// The reply of search3.
pub fn parse_search_results(response: &Object) -> ApiResult<SearchResults> {
    let found = require_object(response, "searchResult3")?;
    Ok(SearchResults {
        artists: parse_array(found, "artist", parse_artist),
        albums: parse_array(found, "album", parse_album),
        songs: parse_array(found, "song", parse_song),
    })
}

pub fn parse_capabilities(response: &Object) -> ApiResult<ServerCapabilities> {
    let mut capabilities = ServerCapabilities::default();
    for value in json::array(json::get(response, "openSubsonicExtensions")) {
        let name = json::string(json::get(json::object_or_empty(value), "name"));
        match name.as_str() {
            "indexBasedQueue" => capabilities.index_based_queue = true,
            "formPost" => capabilities.form_post = true,
            "transcodeOffset" => capabilities.transcode_offset = true,
            "songLyrics" => capabilities.song_lyrics = true,
            _ => {}
        }
    }
    Ok(capabilities)
}

/// True when the object has the key and its value is not null.
fn has_value(object: &Object, key: &str) -> bool {
    object.contains_key(key) && !json::get(object, key).is_null()
}

/// True when the object has a time in the key that is above 0 (a key with the value 0 or null is no time).
fn has_end(object: &Object, key: &str) -> bool {
    has_value(object, key) && integer(object, key) > 0
}

fn parse_cue_line_object(line: &Object, synced: bool, offset_ms: i64) -> LyricLine {
    // A cue and the information if the server gave its end.
    let mut parsed_cues: Vec<(LyricCue, bool)> = Vec::new();
    for cue_value in json::array(json::get(line, "cue")) {
        let Some(cue_object) = json::object(cue_value) else {
            continue;
        };
        let start = if synced {
            integer(cue_object, "start")
                .saturating_sub(offset_ms)
                .max(0)
        } else {
            0
        };
        let has_end = synced && has_end(cue_object, "end");
        let end = if has_end {
            integer(cue_object, "end").saturating_sub(offset_ms).max(0)
        } else {
            0
        };
        parsed_cues.push((
            LyricCue {
                start_ms: start,
                end_ms: end,
                text: json::string(json::get(cue_object, "value")),
            },
            has_end,
        ));
    }
    if synced && !parsed_cues.is_empty() {
        parsed_cues.sort_by_key(|(cue, _)| cue.start_ms);
    }

    let has_line_end = synced && has_end(line, "end");
    let line_end_ms = if has_line_end {
        integer(line, "end").saturating_sub(offset_ms).max(0)
    } else {
        0
    };

    let mut cues: Vec<LyricCue> = Vec::with_capacity(parsed_cues.len());
    for (index, (parsed, cue_has_end)) in parsed_cues.iter().enumerate() {
        let mut cue = parsed.clone();
        if synced && !cue_has_end {
            if let Some((next, _)) = parsed_cues.get(index + 1) {
                cue.end_ms = next.start_ms;
            } else if has_line_end {
                cue.end_ms = line_end_ms;
            }
        }
        cues.push(cue);
    }

    let mut start = 0;
    if synced {
        if has_value(line, "start") {
            start = integer(line, "start").saturating_sub(offset_ms).max(0);
        } else if let Some(first) = cues.first() {
            start = first.start_ms;
        }
    }

    let mut line_text = json::string(json::get(line, "value"));
    if line_text.is_empty() && !cues.is_empty() {
        line_text = cues.iter().map(|cue| cue.text.as_str()).collect();
    }
    LyricLine {
        start_ms: start,
        text: line_text,
        cues,
    }
}

/// The reply of getLyricsBySongId: the sets of lyrics of the song (the main track only). The list is empty for a song without lyrics.
/// The offset of a set is applied to the start of its lines.
pub fn parse_lyrics_list(response: &Object) -> ApiResult<Vec<StructuredLyrics>> {
    // A song without lyrics has an empty object, or no object at all, in some servers.
    let sets = json::array(json::get(
        json::object_or_empty(json::get(response, "lyricsList")),
        "structuredLyrics",
    ));
    let mut result = Vec::new();
    for value in sets {
        let object = json::object_or_empty(value);
        let mut lyrics = StructuredLyrics {
            synced: json::boolean(json::get(object, "synced")),
            offset_ms: integer(object, "offset"),
            language: json::string(json::get(object, "lang")),
            kind: json::string(json::get(object, "kind")),
            lines: Vec::new(),
        };
        let cue_lines = json::array(json::get(object, "cueLine"));
        if !cue_lines.is_empty() {
            for line_value in cue_lines {
                lyrics.lines.push(parse_cue_line_object(
                    json::object_or_empty(line_value),
                    lyrics.synced,
                    lyrics.offset_ms,
                ));
            }
        } else {
            for line_value in json::array(json::get(object, "line")) {
                let line = json::object_or_empty(line_value);
                let start = if lyrics.synced {
                    integer(line, "start")
                        .saturating_sub(lyrics.offset_ms)
                        .max(0)
                } else {
                    0
                };
                lyrics.lines.push(LyricLine {
                    start_ms: start,
                    text: json::string(json::get(line, "value")),
                    cues: Vec::new(),
                });
            }
        }
        if lyrics.synced {
            lyrics.lines.sort_by_key(|line| line.start_ms);
        }
        result.push(lyrics);
    }
    Ok(result)
}

/// The reply of getLyrics: the text of the lyrics. The text is empty when the server has no lyrics for the song.
pub fn parse_lyrics(response: &Object) -> ApiResult<String> {
    Ok(json::string(json::get(
        json::object_or_empty(json::get(response, "lyrics")),
        "value",
    )))
}

/// The fields that both play queue replies share. The server leaves out the entries of an empty queue.
fn parse_play_queue_object(object: &Object) -> ServerPlayQueue {
    ServerPlayQueue {
        songs: parse_array(object, "entry", parse_song),
        current_index: -1,
        position_ms: integer(object, "position"),
        changed: text(object, "changed"),
        changed_by: text(object, "changedBy"),
    }
}

/// The reply of getPlayQueue. The current song is a song id. The first entry with this id is the current song.
pub fn parse_play_queue(response: &Object) -> ApiResult<ServerPlayQueue> {
    let object = require_object(response, "playQueue")?;
    let mut queue = parse_play_queue_object(object);
    let current = text(object, "current");
    if let Some(index) = queue.songs.iter().position(|song| song.id == current) {
        queue.current_index = i32::try_from(index).unwrap_or(i32::MAX);
    }
    if queue.current_index < 0 && !queue.songs.is_empty() {
        queue.current_index = 0;
    }
    Ok(queue)
}

/// The reply of getPlayQueueByIndex.
pub fn parse_play_queue_by_index(response: &Object) -> ApiResult<ServerPlayQueue> {
    let object = require_object(response, "playQueueByIndex")?;
    let mut queue = parse_play_queue_object(object);
    let index = json::try_int(json::get(object, "currentIndex")).unwrap_or(-1);
    let count = queue.songs.len();
    queue.current_index = match usize::try_from(index) {
        Ok(position) if position < count => index,
        _ if count == 0 => -1,
        _ => 0,
    };
    Ok(queue)
}

pub fn parse_bookmark(object: &Object) -> Bookmark {
    let entry_value = json::get(object, "entry");
    let entry_object = if entry_value.is_object() {
        json::object_or_empty(entry_value)
    } else {
        json::object_or_empty(json::get(object, "song"))
    };
    Bookmark {
        entry: parse_song(entry_object),
        position_ms: integer(object, "position").max(0),
        comment: text(object, "comment"),
        username: text(object, "username"),
        created_at: text(object, "created"),
        changed_at: text(object, "changed"),
    }
}

/// The reply of getBookmarks. The list is empty when the user has no bookmarks.
pub fn parse_bookmarks(response: &Object) -> ApiResult<Vec<Bookmark>> {
    let object = require_object(response, "bookmarks")?;
    Ok(parse_array(object, "bookmark", parse_bookmark))
}

pub fn parse_internet_radio_station(object: &Object) -> InternetRadioStation {
    InternetRadioStation {
        id: text(object, "id"),
        name: text(object, "name"),
        stream_url: text(object, "streamUrl"),
        home_page_url: first_text(object, &["homePageUrl", "homepageUrl"]),
        cover_art_id: text(object, "coverArt"),
    }
}

/// The reply of getInternetRadioStations. The list is empty when the server has no stations.
pub fn parse_internet_radio_stations(response: &Object) -> ApiResult<Vec<InternetRadioStation>> {
    let object = require_object(response, "internetRadioStations")?;
    Ok(parse_array(
        object,
        "internetRadioStation",
        parse_internet_radio_station,
    ))
}
