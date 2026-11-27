// SPDX-License-Identifier: GPL-3.0-or-later
//! Test helper that runs `flutterplay-fakeserver` as a child process and drives its HTTP control path.

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::timeout;
use url::Url;

/// The default user name accepted by `flutterplay-fakeserver`.
pub const DEFAULT_USER: &str = "ann";
/// The default password accepted by `flutterplay-fakeserver`.
pub const DEFAULT_PASSWORD: &str = "correct horse";

const START_TIMEOUT: Duration = Duration::from_secs(10);

/// Error returned when starting or controlling `flutterplay-fakeserver` fails.
#[derive(Debug)]
pub struct TestServerError {
    message: String,
}

impl TestServerError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for TestServerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for TestServerError {}

/// Command-line options passed to `flutterplay-fakeserver`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeServerOptions {
    pub artists: i32,
    pub albums: i32,
    pub songs: i32,
    pub no_native: bool,
    pub stream_seconds: i32,
    pub stream_unsized: bool,
    pub stream_rate: i32,
}

impl Default for FakeServerOptions {
    fn default() -> Self {
        Self {
            artists: 20,
            albums: 5,
            songs: 10,
            no_native: false,
            stream_seconds: 0,
            stream_unsized: false,
            stream_rate: 0,
        }
    }
}

/// One scrobble record read from the fake server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrobbleRecord {
    pub song_id: String,
    pub played_at_ms: i64,
    pub submission: bool,
}

/// Play queue state read from or written to the fake server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayQueueState {
    pub ids: Vec<String>,
    pub current: i32,
    pub position: i64,
    pub changed: String,
    pub changed_by: String,
}

/// Stored playlist state read from the fake server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaylistState {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub is_public: bool,
    pub song_ids: Vec<String>,
}

/// Snapshot of the fake server state returned by `GET /__control/state`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerState {
    pub hits: BTreeMap<String, i64>,
    pub scrobbles: Vec<ScrobbleRecord>,
    pub annotation_calls: Vec<String>,
    pub play_queue: PlayQueueState,
    pub play_queue_saves: i64,
    pub starred_ids: Vec<String>,
    pub ratings: BTreeMap<String, i32>,
    pub play_counts: BTreeMap<String, i64>,
    pub playlists: Vec<PlaylistState>,
    pub offline: bool,
    pub failing_endpoint: String,
    pub native_enabled: bool,
    pub native_drops_last_song: bool,
    pub index_based_queue: bool,
    pub transcode_offset: bool,
    pub empty_starred: bool,
    pub recent_album_ids: Vec<String>,
    pub frequent_album_ids: Vec<String>,
    pub similar_songs_available: bool,
    pub artist_info_available: bool,
    pub song_lyrics_extension: bool,
    pub last_scan: String,
    pub removed_songs: Vec<String>,
    pub latency_ms: i32,
    pub missing_songs: i32,
    pub max_album_page_size: i32,
    pub total_songs: i32,
    pub total_albums: i32,
}

/// Partial update sent to `POST /__control/state`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateUpdate {
    pub offline: Option<bool>,
    pub failing_endpoint: Option<String>,
    pub native_enabled: Option<bool>,
    pub native_drops_last_song: Option<bool>,
    pub index_based_queue: Option<bool>,
    pub transcode_offset: Option<bool>,
    pub empty_starred: Option<bool>,
    pub recent_album_ids: Option<Vec<String>>,
    pub frequent_album_ids: Option<Vec<String>>,
    pub similar_songs_available: Option<bool>,
    pub artist_info_available: Option<bool>,
    pub song_lyrics_extension: Option<bool>,
    pub last_scan: Option<String>,
    pub removed_songs: Option<Vec<String>>,
    pub latency_ms: Option<i32>,
    pub missing_songs: Option<i32>,
    pub max_album_page_size: Option<i32>,
    pub starred_ids: Option<Vec<String>>,
    pub ratings: Option<BTreeMap<String, i32>>,
    pub play_queue: Option<PlayQueueState>,
    pub clear_scrobbles: bool,
    pub clear_annotation_calls: bool,
    pub clear_play_counts: bool,
}

/// Playlist payload sent to `POST /__control/playlist`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaylistInput {
    pub id: String,
    pub name: String,
    pub owner: Option<String>,
    pub is_public: bool,
    pub song_ids: Vec<String>,
}

/// One lyrics line sent to `POST /__control/lyrics`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsLineInput {
    pub start_ms: i64,
    pub text: String,
}

/// One word cue sent inside a lyrics cue line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsCueInput {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// One cue line sent to `POST /__control/lyrics`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsCueLineInput {
    pub start_ms: i64,
    pub end_ms: i64,
    pub cues: Vec<LyricsCueInput>,
}

/// Lyrics payload sent to `POST /__control/lyrics`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsInput {
    pub song_id: String,
    pub synced: bool,
    pub offset_ms: i64,
    pub kind: String,
    pub lines: Vec<LyricsLineInput>,
    pub cue_lines: Vec<LyricsCueLineInput>,
    pub extra: bool,
}

/// Running `flutterplay-fakeserver` child process and its HTTP control client.
pub struct FakeServer {
    child: Child,
    _stdout: BufReader<ChildStdout>,
    url: Url,
    http: reqwest::Client,
}

impl FakeServer {
    /// Start `flutterplay-fakeserver` with default options.
    pub async fn start_default() -> Result<Self, TestServerError> {
        Self::start(FakeServerOptions::default()).await
    }

    /// Start `flutterplay-fakeserver` with the given options and wait for its base URL.
    pub async fn start(options: FakeServerOptions) -> Result<Self, TestServerError> {
        let binary = find_binary()?;
        let mut command = Command::new(&binary);
        command
            .arg("--artists")
            .arg(options.artists.to_string())
            .arg("--albums")
            .arg(options.albums.to_string())
            .arg("--songs")
            .arg(options.songs.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);
        if options.no_native {
            command.arg("--no-native");
        }
        if options.stream_seconds > 0 {
            command
                .arg("--stream-seconds")
                .arg(options.stream_seconds.to_string());
        }
        if options.stream_unsized {
            command.arg("--stream-unsized");
        }
        if options.stream_rate > 0 {
            command
                .arg("--stream-rate")
                .arg(options.stream_rate.to_string());
        }

        let mut child = command.spawn().map_err(|error| {
            TestServerError::new(format!("Cannot start {}: {error}", binary.display()))
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            TestServerError::new("Cannot capture stdout of flutterplay-fakeserver.")
        })?;
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let read_result = timeout(START_TIMEOUT, reader.read_line(&mut line)).await;
        match read_result {
            Ok(Ok(0)) => {
                let _ = child.start_kill();
                return Err(TestServerError::new(
                    "flutterplay-fakeserver closed stdout before it wrote its URL.",
                ));
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                let _ = child.start_kill();
                return Err(TestServerError::new(format!(
                    "Cannot read URL from flutterplay-fakeserver: {error}"
                )));
            }
            Err(_) => {
                let _ = child.start_kill();
                return Err(TestServerError::new(
                    "Timed out while waiting for the URL of flutterplay-fakeserver.",
                ));
            }
        }
        let url = Url::parse(line.trim()).map_err(|error| {
            let _ = child.start_kill();
            TestServerError::new(format!(
                "Invalid URL printed by flutterplay-fakeserver ({:?}): {error}",
                line.trim()
            ))
        })?;
        let http = reqwest::Client::builder()
            .no_proxy()
            .build()
            .map_err(|error| {
                let _ = child.start_kill();
                TestServerError::new(format!("Cannot build control HTTP client: {error}"))
            })?;

        Ok(Self {
            child,
            _stdout: reader,
            url,
            http,
        })
    }

    /// Return the base URL of the running server.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Return the base URL as a string slice.
    pub fn base_url(&self) -> &str {
        self.url.as_str().trim_end_matches('/')
    }

    /// Return the default user name accepted by the server.
    pub fn user(&self) -> &'static str {
        DEFAULT_USER
    }

    /// Return the default password accepted by the server.
    pub fn password(&self) -> &'static str {
        DEFAULT_PASSWORD
    }

    /// Read the full control state from `GET /__control/state`.
    pub async fn state(&self) -> Result<ServerState, TestServerError> {
        let target = self.control_url("state")?;
        let response = self
            .http
            .get(target)
            .send()
            .await
            .map_err(|error| TestServerError::new(format!("Control GET failed: {error}")))?;
        let value = parse_json_response(response).await?;
        parse_server_state(&value)
    }

    /// Apply a partial state update with `POST /__control/state`.
    pub async fn set_state(&self, update: &StateUpdate) -> Result<ServerState, TestServerError> {
        let value = self.post_json("state", &serialize_update(update)).await?;
        parse_server_state(&value)
    }

    /// Clear all recorded request hits with `POST /__control/clear-hits`.
    pub async fn clear_hits(&self) -> Result<(), TestServerError> {
        self.post_json("clear-hits", &json!({})).await?;
        Ok(())
    }

    /// Change the number of songs in an album with `POST /__control/album-song-count`.
    pub async fn set_album_song_count(
        &self,
        artist: i32,
        album: i32,
        count: i32,
    ) -> Result<(), TestServerError> {
        self.post_json(
            "album-song-count",
            &json!({ "artist": artist, "album": album, "count": count }),
        )
        .await?;
        Ok(())
    }

    /// Add or replace a playlist with `POST /__control/playlist`.
    pub async fn set_playlist(&self, playlist: &PlaylistInput) -> Result<(), TestServerError> {
        let mut body = Map::new();
        body.insert("id".to_owned(), Value::String(playlist.id.clone()));
        body.insert("name".to_owned(), Value::String(playlist.name.clone()));
        if let Some(owner) = &playlist.owner {
            body.insert("owner".to_owned(), Value::String(owner.clone()));
        }
        body.insert("isPublic".to_owned(), Value::Bool(playlist.is_public));
        body.insert(
            "songIds".to_owned(),
            Value::Array(
                playlist
                    .song_ids
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
        self.post_json("playlist", &Value::Object(body)).await?;
        Ok(())
    }

    /// Remove a playlist with `POST /__control/remove-playlist`.
    pub async fn remove_playlist(&self, id: &str) -> Result<(), TestServerError> {
        self.post_json("remove-playlist", &json!({ "id": id }))
            .await?;
        Ok(())
    }

    /// Set lyrics for a song with `POST /__control/lyrics`.
    pub async fn set_lyrics(&self, lyrics: &LyricsInput) -> Result<(), TestServerError> {
        let lines: Vec<Value> = lyrics
            .lines
            .iter()
            .map(|line| json!({ "startMs": line.start_ms, "text": line.text }))
            .collect();
        let cue_lines: Vec<Value> = lyrics
            .cue_lines
            .iter()
            .map(|line| {
                let cues: Vec<Value> = line
                    .cues
                    .iter()
                    .map(|cue| {
                        json!({
                            "startMs": cue.start_ms,
                            "endMs": cue.end_ms,
                            "text": cue.text
                        })
                    })
                    .collect();
                json!({
                    "startMs": line.start_ms,
                    "endMs": line.end_ms,
                    "cues": cues
                })
            })
            .collect();
        self.post_json(
            "lyrics",
            &json!({
                "songId": lyrics.song_id,
                "synced": lyrics.synced,
                "offsetMs": lyrics.offset_ms,
                "kind": lyrics.kind,
                "lines": lines,
                "cueLines": cue_lines,
                "extra": lyrics.extra
            }),
        )
        .await?;
        Ok(())
    }

    /// Clear lyrics for one song or for all songs with `POST /__control/lyrics`.
    pub async fn clear_lyrics(&self, song_id: Option<&str>) -> Result<(), TestServerError> {
        self.post_json(
            "lyrics",
            &json!({
                "songId": song_id.unwrap_or_default(),
                "clear": true
            }),
        )
        .await?;
        Ok(())
    }

    /// Stop the server process and wait for it to exit.
    pub async fn stop(mut self) -> Result<(), TestServerError> {
        self.child.kill().await.map_err(|error| {
            TestServerError::new(format!("Cannot stop flutterplay-fakeserver: {error}"))
        })?;
        Ok(())
    }

    fn control_url(&self, endpoint: &str) -> Result<Url, TestServerError> {
        self.url
            .join(&format!("/__control/{endpoint}"))
            .map_err(|error| TestServerError::new(format!("Invalid control path: {error}")))
    }

    async fn post_json(&self, endpoint: &str, body: &Value) -> Result<Value, TestServerError> {
        let target = self.control_url(endpoint)?;
        let bytes = serde_json::to_vec(body)
            .map_err(|error| TestServerError::new(format!("Cannot encode JSON: {error}")))?;
        let response = self
            .http
            .post(target)
            .header("content-type", "application/json")
            .body(bytes)
            .send()
            .await
            .map_err(|error| TestServerError::new(format!("Control POST failed: {error}")))?;
        parse_json_response(response).await
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.try_wait();
    }
}

fn find_binary() -> Result<PathBuf, TestServerError> {
    if let Some(path) = env::var_os("FLUTTERPLAY_FAKESERVER")
        && !path.is_empty()
    {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Ok(candidate);
        }
        return Err(TestServerError::new(format!(
            "FLUTTERPLAY_FAKESERVER points to a missing file: {}",
            candidate.display()
        )));
    }
    let fallback =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../build/bin/flutterplay-fakeserver");
    if fallback.is_file() {
        return Ok(fallback);
    }
    Err(TestServerError::new(format!(
        "Cannot find flutterplay-fakeserver. Set FLUTTERPLAY_FAKESERVER or build {}",
        fallback.display()
    )))
}

async fn parse_json_response(response: reqwest::Response) -> Result<Value, TestServerError> {
    let status = response.status();
    let body = response
        .bytes()
        .await
        .map_err(|error| TestServerError::new(format!("Cannot read control response: {error}")))?;
    if !status.is_success() {
        return Err(TestServerError::new(format!(
            "Control request returned status {}: {}",
            status.as_u16(),
            String::from_utf8_lossy(&body)
        )));
    }
    serde_json::from_slice(&body)
        .map_err(|error| TestServerError::new(format!("Invalid control JSON response: {error}")))
}

fn serialize_update(update: &StateUpdate) -> Value {
    let mut map = Map::new();
    if let Some(value) = update.offline {
        map.insert("offline".to_owned(), Value::Bool(value));
    }
    if let Some(value) = &update.failing_endpoint {
        map.insert("failingEndpoint".to_owned(), Value::String(value.clone()));
    }
    if let Some(value) = update.native_enabled {
        map.insert("nativeEnabled".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.native_drops_last_song {
        map.insert("nativeDropsLastSong".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.index_based_queue {
        map.insert("indexBasedQueue".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.transcode_offset {
        map.insert("transcodeOffset".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.empty_starred {
        map.insert("emptyStarred".to_owned(), Value::Bool(value));
    }
    if let Some(value) = &update.recent_album_ids {
        map.insert("recentAlbumIds".to_owned(), string_array(value));
    }
    if let Some(value) = &update.frequent_album_ids {
        map.insert("frequentAlbumIds".to_owned(), string_array(value));
    }
    if let Some(value) = update.similar_songs_available {
        map.insert("similarSongsAvailable".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.artist_info_available {
        map.insert("artistInfoAvailable".to_owned(), Value::Bool(value));
    }
    if let Some(value) = update.song_lyrics_extension {
        map.insert("songLyricsExtension".to_owned(), Value::Bool(value));
    }
    if let Some(value) = &update.last_scan {
        map.insert("lastScan".to_owned(), Value::String(value.clone()));
    }
    if let Some(value) = &update.removed_songs {
        map.insert("removedSongs".to_owned(), string_array(value));
    }
    if let Some(value) = update.latency_ms {
        map.insert("latencyMs".to_owned(), json!(value));
    }
    if let Some(value) = update.missing_songs {
        map.insert("missingSongs".to_owned(), json!(value));
    }
    if let Some(value) = update.max_album_page_size {
        map.insert("maxAlbumPageSize".to_owned(), json!(value));
    }
    if let Some(value) = &update.starred_ids {
        map.insert("starredIds".to_owned(), string_array(value));
    }
    if let Some(ratings) = &update.ratings {
        let mut ratings_map = Map::new();
        for (song_id, rating) in ratings {
            ratings_map.insert(song_id.clone(), json!(rating));
        }
        map.insert("ratings".to_owned(), Value::Object(ratings_map));
    }
    if let Some(queue) = &update.play_queue {
        map.insert(
            "playQueue".to_owned(),
            json!({
                "ids": queue.ids,
                "current": queue.current,
                "position": queue.position,
                "changed": queue.changed,
                "changedBy": queue.changed_by
            }),
        );
    }
    if update.clear_scrobbles {
        map.insert("clearScrobbles".to_owned(), Value::Bool(true));
    }
    if update.clear_annotation_calls {
        map.insert("clearAnnotationCalls".to_owned(), Value::Bool(true));
    }
    if update.clear_play_counts {
        map.insert("clearPlayCounts".to_owned(), Value::Bool(true));
    }
    Value::Object(map)
}

fn string_array(items: &[String]) -> Value {
    Value::Array(items.iter().cloned().map(Value::String).collect())
}

fn parse_server_state(value: &Value) -> Result<ServerState, TestServerError> {
    let obj = value
        .as_object()
        .ok_or_else(|| TestServerError::new("Control state is not a JSON object."))?;

    let mut hits = BTreeMap::new();
    if let Some(hits_obj) = obj.get("hits").and_then(Value::as_object) {
        for (path, count) in hits_obj {
            hits.insert(path.clone(), count.as_i64().unwrap_or_default());
        }
    }

    let scrobbles = obj
        .get("scrobbles")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| ScrobbleRecord {
                    song_id: str_field(item, "songId"),
                    played_at_ms: item
                        .get("playedAtMs")
                        .and_then(Value::as_i64)
                        .unwrap_or_default(),
                    submission: item
                        .get("submission")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                })
                .collect()
        })
        .unwrap_or_default();

    let play_queue = obj
        .get("playQueue")
        .map(|queue| PlayQueueState {
            ids: str_array_field(queue, "ids"),
            current: queue
                .get("current")
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or_default(),
            position: queue
                .get("position")
                .and_then(Value::as_i64)
                .unwrap_or_default(),
            changed: str_field(queue, "changed"),
            changed_by: str_field(queue, "changedBy"),
        })
        .unwrap_or_default();

    let mut ratings = BTreeMap::new();
    if let Some(ratings_obj) = obj.get("ratings").and_then(Value::as_object) {
        for (song_id, rating) in ratings_obj {
            if let Some(value) = rating.as_i64().and_then(|v| i32::try_from(v).ok()) {
                ratings.insert(song_id.clone(), value);
            }
        }
    }

    let mut play_counts = BTreeMap::new();
    if let Some(counts_obj) = obj.get("playCounts").and_then(Value::as_object) {
        for (song_id, count) in counts_obj {
            if let Some(value) = count.as_i64() {
                play_counts.insert(song_id.clone(), value);
            }
        }
    }

    let playlists = obj
        .get("playlists")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| PlaylistState {
                    id: str_field(item, "id"),
                    name: str_field(item, "name"),
                    owner: str_field(item, "owner"),
                    is_public: item
                        .get("isPublic")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    song_ids: str_array_field(item, "songIds"),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(ServerState {
        hits,
        scrobbles,
        annotation_calls: str_array_field(value, "annotationCalls"),
        play_queue,
        play_queue_saves: i64_field(value, "playQueueSaves"),
        starred_ids: str_array_field(value, "starredIds"),
        ratings,
        play_counts,
        playlists,
        offline: bool_field(value, "offline"),
        failing_endpoint: str_field(value, "failingEndpoint"),
        native_enabled: bool_field(value, "nativeEnabled"),
        native_drops_last_song: bool_field(value, "nativeDropsLastSong"),
        index_based_queue: bool_field(value, "indexBasedQueue"),
        transcode_offset: bool_field(value, "transcodeOffset"),
        empty_starred: bool_field(value, "emptyStarred"),
        recent_album_ids: str_array_field(value, "recentAlbumIds"),
        frequent_album_ids: str_array_field(value, "frequentAlbumIds"),
        similar_songs_available: bool_field(value, "similarSongsAvailable"),
        artist_info_available: bool_field(value, "artistInfoAvailable"),
        song_lyrics_extension: bool_field(value, "songLyricsExtension"),
        last_scan: str_field(value, "lastScan"),
        removed_songs: str_array_field(value, "removedSongs"),
        latency_ms: i32_field(value, "latencyMs"),
        missing_songs: i32_field(value, "missingSongs"),
        max_album_page_size: i32_field(value, "maxAlbumPageSize"),
        total_songs: i32_field(value, "totalSongs"),
        total_albums: i32_field(value, "totalAlbums"),
    })
}

fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn i64_field(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_default()
}

fn i32_field(value: &Value, key: &str) -> i32 {
    value
        .get(key)
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or_default()
}

fn str_array_field(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
