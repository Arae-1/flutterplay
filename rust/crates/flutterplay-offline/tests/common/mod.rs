// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared test fixture, mock Navidrome HTTP server, and platform stubs for offline tests.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_api::query::parse_query;
use flutterplay_api::subsonic_auth::make_token;
use flutterplay_api::{ApiTransport, ReqwestTransport, SubsonicClient};
use flutterplay_offline::{
    BoxFuture, LibraryHandle, LyricsFetchOutcome, LyricsFetcher, LyricsRequest, OfflineFile,
    OfflineStore, PinKind, TokioRuntime,
};
use flutterplay_platform::Paths;
use flutterplay_types::{ServerProfile, Song, StructuredLyrics};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinSet;

pub const USER: &str = "ann";
pub const PASSWORD: &str = "correct horse";
pub const DEFAULT_UPDATED_AT: &str = "2026-10-01T08:00:00Z";
pub const DEFAULT_LAST_MODIFIED: &str = "Thu, 01 Oct 2026 08:00:00 GMT";
pub const ONE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0x50,
    0x0F, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub struct TestPaths {
    pub data: String,
    pub cache: String,
    pub config: String,
    pub download: String,
}

impl TestPaths {
    pub fn in_dir(root: &std::path::Path) -> Self {
        Self {
            data: root.to_string_lossy().into_owned(),
            cache: root.join("cache").to_string_lossy().into_owned(),
            config: root.join("config").to_string_lossy().into_owned(),
            download: root.join("downloads").to_string_lossy().into_owned(),
        }
    }
}

impl Paths for TestPaths {
    fn data_dir(&self) -> String {
        self.data.clone()
    }
    fn cache_dir(&self) -> String {
        self.cache.clone()
    }
    fn config_dir(&self) -> String {
        self.config.clone()
    }
    fn download_dir(&self) -> String {
        self.download.clone()
    }
}

pub struct TestLyricsFetcher {
    client: Arc<SubsonicClient>,
}

impl TestLyricsFetcher {
    pub fn new(client: Arc<SubsonicClient>) -> Self {
        Self { client }
    }
}

fn choose_structured(sets: Vec<StructuredLyrics>) -> Option<StructuredLyrics> {
    let mut best: Option<(i32, StructuredLyrics)> = None;
    for set in sets {
        if set.lines.is_empty() || set.kind == "translation" {
            continue;
        }
        let is_main = set.kind.is_empty() || set.kind == "main";
        let has_cues = set.lines.iter().any(|l| !l.cues.is_empty());
        let score = if set.synced {
            if is_main {
                if has_cues { 4 } else { 3 }
            } else {
                2
            }
        } else if is_main {
            1
        } else {
            0
        };
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, set));
        }
    }
    best.map(|(_, s)| s)
}

impl LyricsFetcher for TestLyricsFetcher {
    fn fetch(&self, request: LyricsRequest) -> BoxFuture<LyricsFetchOutcome> {
        let client = Arc::clone(&self.client);
        Box::pin(async move {
            match client.get_lyrics_by_song_id(&request.song_id).await {
                Ok(sets) => match choose_structured(sets) {
                    Some(lyrics) => LyricsFetchOutcome::Found {
                        lyrics,
                        source: "server".to_owned(),
                    },
                    None => LyricsFetchOutcome::NotFound,
                },
                Err(_) => LyricsFetchOutcome::Failed,
            }
        })
    }
}

#[derive(Debug, Clone)]
pub struct StreamCut {
    pub bytes: usize,
    pub once: bool,
}

#[derive(Debug, Clone)]
pub struct StreamCall {
    pub song_id: String,
    pub format: String,
    pub max_bit_rate: i32,
    pub estimate_content_length: bool,
    pub range: String,
    pub if_range: String,
    pub status: u16,
}

#[derive(Debug, Clone)]
pub struct ScrobbleCall {
    pub song_id: String,
    pub played_at_ms: i64,
    pub submission: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StoredPlayQueue {
    pub ids: Vec<String>,
    pub current: i32,
    pub position: i64,
}

#[derive(Debug, Clone)]
pub struct StoredPlaylist {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub is_public: bool,
    pub song_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FakeLyrics {
    pub synced: bool,
    pub offset_ms: i64,
    pub lines: Vec<(i64, String)>,
}

pub struct ServerState {
    pub artists: i32,
    pub albums_per_artist: i32,
    pub songs_per_album: i32,
    pub album_song_counts: HashMap<(i32, i32), i32>,
    pub offline: bool,
    pub failing_endpoint: String,
    pub latency_ms: u64,
    pub removed_songs: HashSet<String>,
    pub song_sizes: HashMap<String, i64>,
    pub song_suffixes: HashMap<String, String>,
    pub song_updated_at: HashMap<String, String>,
    pub song_files: HashMap<String, Vec<u8>>,
    pub transcode_seekable: bool,
    pub error_body_songs: HashSet<String>,
    pub failing_songs: HashSet<String>,
    pub fail_next_streams: i32,
    pub stream_cuts: HashMap<String, StreamCut>,
    pub stream_calls: Vec<StreamCall>,
    pub hits: HashMap<String, i32>,
    pub playlists: Vec<StoredPlaylist>,
    pub lyrics: HashMap<String, FakeLyrics>,
    pub scrobbles: Vec<ScrobbleCall>,
    pub annotation_calls: Vec<String>,
    pub starred_ids: HashSet<String>,
    pub ratings: HashMap<String, i32>,
    pub play_queue: StoredPlayQueue,
    pub play_queue_saves: i32,
}

impl ServerState {
    fn new(albums: i32, songs_per_album: i32) -> Self {
        Self {
            artists: 1,
            albums_per_artist: albums,
            songs_per_album,
            album_song_counts: HashMap::new(),
            offline: false,
            failing_endpoint: String::new(),
            latency_ms: 0,
            removed_songs: HashSet::new(),
            song_sizes: HashMap::new(),
            song_suffixes: HashMap::new(),
            song_updated_at: HashMap::new(),
            song_files: HashMap::new(),
            transcode_seekable: false,
            error_body_songs: HashSet::new(),
            failing_songs: HashSet::new(),
            fail_next_streams: 0,
            stream_cuts: HashMap::new(),
            stream_calls: Vec::new(),
            hits: HashMap::new(),
            playlists: vec![StoredPlaylist {
                id: "p1".to_owned(),
                name: "Favourites mix".to_owned(),
                owner: USER.to_owned(),
                is_public: false,
                song_ids: vec!["s0-0-1".to_owned(), "s0-0-0".to_owned()],
            }],
            lyrics: HashMap::new(),
            scrobbles: Vec::new(),
            annotation_calls: Vec::new(),
            starred_ids: HashSet::from(["s0-0-0".to_owned(), "al0-0".to_owned()]),
            ratings: HashMap::new(),
            play_queue: StoredPlayQueue::default(),
            play_queue_saves: 0,
        }
    }

    fn songs_in_album(&self, artist: i32, album: i32) -> i32 {
        self.album_song_counts
            .get(&(artist, album))
            .copied()
            .unwrap_or(self.songs_per_album)
    }

    fn knows(&self, id: &str) -> bool {
        if self.removed_songs.contains(id) {
            return false;
        }
        if let Some(rest) = id.strip_prefix('s') {
            let parts: Vec<&str> = rest.split('-').collect();
            if parts.len() == 3
                && let (Ok(a), Ok(al), Ok(s)) = (
                    parts[0].parse::<i32>(),
                    parts[1].parse::<i32>(),
                    parts[2].parse::<i32>(),
                )
            {
                return a >= 0
                    && a < self.artists
                    && al >= 0
                    && al < self.albums_per_artist
                    && s >= 0
                    && s < self.songs_in_album(a, al);
            }
        }
        if let Some(rest) = id.strip_prefix("al") {
            let parts: Vec<&str> = rest.split('-').collect();
            if parts.len() == 2
                && let (Ok(a), Ok(al)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>())
            {
                return a >= 0 && a < self.artists && al >= 0 && al < self.albums_per_artist;
            }
        }
        false
    }

    pub fn file_of(&self, id: &str) -> Vec<u8> {
        self.song_files
            .get(id)
            .cloned()
            .unwrap_or_else(|| default_song_file(id))
    }

    fn song_json(&self, artist: i32, album: i32, song: i32) -> Value {
        let id = format!("s{artist}-{album}-{song}");
        let suffix = self
            .song_suffixes
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "flac".to_owned());
        let size = self.song_sizes.get(&id).copied().unwrap_or(30_000_000);
        json!({
            "id": id,
            "parent": format!("al{artist}-{album}"),
            "isDir": false,
            "title": format!("Song {artist:04}-{album}-{song:02}"),
            "album": format!("Album {artist:04}-{album}"),
            "albumId": format!("al{artist}-{album}"),
            "artist": format!("Artist {artist:04}"),
            "artistId": format!("ar{artist}"),
            "track": song + 1,
            "discNumber": 1,
            "year": 2020,
            "genre": "Rock",
            "coverArt": format!("mf-{id}"),
            "duration": 200,
            "bitRate": 900,
            "size": size,
            "suffix": suffix,
            "contentType": "audio/flac",
            "isVideo": false,
            "path": format!("Artist/Album/{song}.flac"),
            "playCount": 0
        })
    }

    fn song_json_by_id(&self, id: &str) -> Option<Value> {
        let rest = id.strip_prefix('s')?;
        let parts: Vec<&str> = rest.split('-').collect();
        if parts.len() != 3 {
            return None;
        }
        let a = parts[0].parse::<i32>().ok()?;
        let al = parts[1].parse::<i32>().ok()?;
        let s = parts[2].parse::<i32>().ok()?;
        if !self.knows(id) {
            return None;
        }
        Some(self.song_json(a, al, s))
    }
}

pub fn default_song_file(id: &str) -> Vec<u8> {
    let mut data = vec![0xFFu8; 4096];
    data[0] = 0xFF;
    data[1] = 0xFB;
    data.extend_from_slice(id.as_bytes());
    data
}

pub fn transcode_of(original: &[u8], bit_rate_kbps: i32) -> Vec<u8> {
    const FULL_RATE: usize = 320;
    const MIN_LEN: usize = 2048;
    let rate = bit_rate_kbps.clamp(1, FULL_RATE as i32) as usize;
    let wanted = original.len() * rate / FULL_RATE;
    let take = wanted.max(MIN_LEN).min(original.len());
    original[..take].to_vec()
}

fn http_date(iso: &str) -> &'static str {
    if iso == DEFAULT_UPDATED_AT {
        DEFAULT_LAST_MODIFIED
    } else {
        "Sun, 01 Nov 2026 00:00:00 GMT"
    }
}

fn subsonic_ok(inner: Value) -> Vec<u8> {
    let mut obj = inner.as_object().cloned().unwrap_or_default();
    obj.insert("status".to_owned(), Value::from("ok"));
    obj.insert("version".to_owned(), Value::from("1.16.1"));
    obj.insert("type".to_owned(), Value::from("navidrome"));
    obj.insert("openSubsonic".to_owned(), Value::from(true));
    serde_json::to_vec(&json!({ "subsonic-response": Value::Object(obj) })).unwrap()
}

fn subsonic_failed(code: i32, message: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "subsonic-response": {
            "status": "failed",
            "version": "1.16.1",
            "error": {
                "code": code,
                "message": message
            }
        }
    }))
    .unwrap()
}

struct MockResponse {
    status: u16,
    content_type: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    no_length: bool,
    cut_after: Option<usize>,
}

impl MockResponse {
    fn json(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type: "application/json".to_owned(),
            headers: Vec::new(),
            body,
            no_length: false,
            cut_after: None,
        }
    }
}

pub struct MockNavidrome {
    port: u16,
    pub state: Arc<Mutex<ServerState>>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl MockNavidrome {
    pub async fn start_new(albums: i32, songs_per_album: i32) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(ServerState::new(albums, songs_per_album)));
        let task = tokio::spawn(accept_loop(listener, Arc::clone(&state)));
        Self {
            port,
            state,
            task: Mutex::new(Some(task)),
        }
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn stop(&self) {
        if let Some(handle) = self.task.lock().unwrap().take() {
            handle.abort();
        }
    }

    pub async fn start(&self) {
        self.stop();
        let listener = TcpListener::bind(("127.0.0.1", self.port))
            .await
            .expect("rebind loopback");
        let handle = tokio::spawn(accept_loop(listener, Arc::clone(&self.state)));
        *self.task.lock().unwrap() = Some(handle);
    }

    pub fn hits(&self, path: &str) -> i32 {
        self.state
            .lock()
            .unwrap()
            .hits
            .get(path)
            .copied()
            .unwrap_or(0)
    }

    pub fn clear_hits(&self) {
        self.state.lock().unwrap().hits.clear();
    }

    pub fn stream_calls(&self) -> Vec<StreamCall> {
        self.state.lock().unwrap().stream_calls.clone()
    }

    pub fn set_album_song_count(&self, artist: i32, album: i32, count: i32) {
        self.state
            .lock()
            .unwrap()
            .album_song_counts
            .insert((artist, album), count);
    }

    pub fn add_playlist(
        &self,
        id: &str,
        name: &str,
        owner: &str,
        is_public: bool,
        song_ids: &[&str],
    ) {
        let mut guard = self.state.lock().unwrap();
        let item = StoredPlaylist {
            id: id.to_owned(),
            name: name.to_owned(),
            owner: owner.to_owned(),
            is_public,
            song_ids: song_ids.iter().map(|s| (*s).to_owned()).collect(),
        };
        if let Some(existing) = guard.playlists.iter_mut().find(|p| p.id == id) {
            *existing = item;
        } else {
            guard.playlists.push(item);
        }
    }

    pub fn remove_playlist(&self, id: &str) {
        self.state.lock().unwrap().playlists.retain(|p| p.id != id);
    }

    pub fn file_of(&self, id: &str) -> Vec<u8> {
        self.state.lock().unwrap().file_of(id)
    }
}

impl Drop for MockNavidrome {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn accept_loop(listener: TcpListener, state: Arc<Mutex<ServerState>>) {
    let mut conns = JoinSet::new();
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let state = Arc::clone(&state);
        conns.spawn(async move {
            handle_conn(stream, state).await;
        });
    }
}

async fn handle_conn(mut stream: tokio::net::TcpStream, state: Arc<Mutex<ServerState>>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let Ok(n) = stream.read(&mut tmp).await else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let header_text = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts.next().unwrap_or("GET").to_owned();
    let target = req_parts.next().unwrap_or("/");
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    while buf.len() - header_end < content_len {
        let Ok(n) = stream.read(&mut tmp).await else {
            return;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[header_end..(header_end + content_len).min(buf.len())].to_vec();

    let latency_ms = state.lock().unwrap().latency_ms;
    if latency_ms > 0 {
        tokio::time::sleep(Duration::from_millis(latency_ms)).await;
    }

    let response = dispatch(&state, &method, path, raw_query, &headers, &body);
    let reason = match response.status {
        200 => "OK",
        206 => "Partial Content",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    };

    let mut out = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nConnection: close\r\n",
        response.status, reason, response.content_type
    );
    for (k, v) in &response.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    if response.no_length {
        out.push_str("Transfer-Encoding: chunked\r\n\r\n");
        let _ = stream.write_all(out.as_bytes()).await;
        if let Some(cut) = response.cut_after {
            let chunk_data = &response.body[..cut.min(response.body.len())];
            if !chunk_data.is_empty() {
                let head = format!("{:x}\r\n", chunk_data.len());
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(chunk_data).await;
                let _ = stream.write_all(b"\r\n").await;
            }
            let _ = stream.flush().await;
            return;
        }
        if !response.body.is_empty() {
            let head = format!("{:x}\r\n", response.body.len());
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&response.body).await;
            let _ = stream.write_all(b"\r\n").await;
        }
        let _ = stream.write_all(b"0\r\n\r\n").await;
    } else {
        out.push_str(&format!("Content-Length: {}\r\n\r\n", response.body.len()));
        let _ = stream.write_all(out.as_bytes()).await;
        let payload = if let Some(cut) = response.cut_after {
            &response.body[..cut.min(response.body.len())]
        } else {
            &response.body
        };
        let _ = stream.write_all(payload).await;
    }
    let _ = stream.flush().await;
}

fn dispatch(
    state: &Arc<Mutex<ServerState>>,
    method: &str,
    path: &str,
    raw_query: &str,
    headers: &HashMap<String, String>,
    body: &[u8],
) -> MockResponse {
    let mut s = state.lock().unwrap();
    *s.hits.entry(path.to_owned()).or_insert(0) += 1;

    if s.offline {
        return MockResponse::json(503, b"Service Unavailable".to_vec());
    }

    let endpoint = path.strip_prefix("/rest/").unwrap_or("");
    let params = if method == "POST" {
        parse_query(&String::from_utf8_lossy(body))
    } else {
        parse_query(raw_query)
    };
    let param = |key: &str| -> String {
        params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let param_all = |key: &str| -> Vec<String> {
        params
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .collect()
    };

    let salt = param("s");
    let auth = param("u") == USER && !salt.is_empty() && param("t") == make_token(PASSWORD, &salt);
    if !auth {
        return MockResponse::json(200, subsonic_failed(40, "Wrong username or password"));
    }

    if endpoint == "star" || endpoint == "unstar" || endpoint == "setRating" {
        let mut call = format!("{endpoint} {}", param("id"));
        if endpoint == "setRating" {
            call.push_str(&format!(" {}", param("rating")));
        }
        s.annotation_calls.push(call);
    }

    if endpoint == s.failing_endpoint {
        return MockResponse::json(200, subsonic_failed(0, "A generic error"));
    }

    match endpoint {
        "ping" => MockResponse::json(200, subsonic_ok(json!({}))),
        "getOpenSubsonicExtensions" => MockResponse::json(
            200,
            subsonic_ok(json!({
                "openSubsonicExtensions": [
                    { "name": "formPost", "versions": [1] },
                    { "name": "transcodeOffset", "versions": [1] },
                    { "name": "songLyrics", "versions": [1] },
                    { "name": "indexBasedQueue", "versions": [1] }
                ]
            })),
        ),
        "getGenres" => MockResponse::json(200, subsonic_ok(json!({ "genres": { "genre": [] } }))),
        "getAlbum" => {
            let id = param("id");
            let Some(rest) = id.strip_prefix("al") else {
                return MockResponse::json(200, subsonic_failed(70, "Album not found"));
            };
            let parts: Vec<&str> = rest.split('-').collect();
            let (Some(Ok(a)), Some(Ok(al))) = (
                parts.first().map(|v| v.parse::<i32>()),
                parts.get(1).map(|v| v.parse::<i32>()),
            ) else {
                return MockResponse::json(200, subsonic_failed(70, "Album not found"));
            };
            if !s.knows(&id) {
                return MockResponse::json(200, subsonic_failed(70, "Album not found"));
            }
            let count = s.songs_in_album(a, al);
            let mut songs = Vec::new();
            for i in 0..count {
                let sid = format!("s{a}-{al}-{i}");
                if !s.removed_songs.contains(&sid) {
                    songs.push(s.song_json(a, al, i));
                }
            }
            MockResponse::json(
                200,
                subsonic_ok(json!({
                    "album": {
                        "id": id,
                        "name": format!("Album {a:04}-{al}"),
                        "artist": format!("Artist {a:04}"),
                        "artistId": format!("ar{a}"),
                        "coverArt": format!("al-al{a}-{al}"),
                        "songCount": songs.len(),
                        "duration": songs.len() * 200,
                        "year": 2020,
                        "genre": "Rock",
                        "song": songs
                    }
                })),
            )
        }
        "getPlaylist" => {
            let id = param("id");
            let Some(pl) = s.playlists.iter().find(|p| p.id == id).cloned() else {
                return MockResponse::json(200, subsonic_failed(70, "Playlist not found"));
            };
            let entries: Vec<Value> = pl
                .song_ids
                .iter()
                .filter_map(|sid| s.song_json_by_id(sid))
                .collect();
            MockResponse::json(
                200,
                subsonic_ok(json!({
                    "playlist": {
                        "id": pl.id,
                        "name": pl.name,
                        "owner": pl.owner,
                        "public": pl.is_public,
                        "songCount": entries.len(),
                        "duration": entries.len() * 200,
                        "entry": entries
                    }
                })),
            )
        }
        "getSong" => {
            let id = param("id");
            if let Some(song) = s.song_json_by_id(&id) {
                MockResponse::json(200, subsonic_ok(json!({ "song": song })))
            } else {
                MockResponse::json(200, subsonic_failed(70, "Song not found"))
            }
        }
        "getLyricsBySongId" => {
            let id = param("id");
            if !s.knows(&id) {
                return MockResponse::json(200, subsonic_failed(70, "Song not found"));
            }
            let mut list = Vec::new();
            if let Some(fl) = s.lyrics.get(&id) {
                let lines: Vec<Value> = fl
                    .lines
                    .iter()
                    .map(|(ms, txt)| json!({ "start": ms, "value": txt }))
                    .collect();
                list.push(json!({
                    "synced": fl.synced,
                    "lang": "eng",
                    "line": lines
                }));
            }
            MockResponse::json(
                200,
                subsonic_ok(json!({ "lyricsList": { "structuredLyrics": list } })),
            )
        }
        "getCoverArt" => {
            let id = param("id");
            if id.is_empty() || id.starts_with("none") {
                return MockResponse::json(200, subsonic_failed(70, "Artwork not found"));
            }
            MockResponse {
                status: 200,
                content_type: "image/png".to_owned(),
                headers: Vec::new(),
                body: ONE_PIXEL_PNG.to_vec(),
                no_length: false,
                cut_after: None,
            }
        }
        "scrobble" => {
            let id = param("id");
            if !s.knows(&id) {
                return MockResponse::json(200, subsonic_failed(70, "Song not found"));
            }
            let time = param("time").parse::<i64>().unwrap_or(0);
            let submission = param("submission") != "false";
            s.scrobbles.push(ScrobbleCall {
                song_id: id,
                played_at_ms: time,
                submission,
            });
            MockResponse::json(200, subsonic_ok(json!({})))
        }
        "star" | "unstar" => {
            let id = param("id");
            if endpoint == "star" {
                s.starred_ids.insert(id);
            } else {
                s.starred_ids.remove(&id);
            }
            MockResponse::json(200, subsonic_ok(json!({})))
        }
        "setRating" => {
            let id = param("id");
            let rating = param("rating").parse::<i32>().unwrap_or(0);
            s.ratings.insert(id, rating);
            MockResponse::json(200, subsonic_ok(json!({})))
        }
        "savePlayQueueByIndex" | "savePlayQueue" => {
            let ids = param_all("id");
            let current = param("currentIndex").parse::<i32>().unwrap_or(0);
            let position = param("position").parse::<i64>().unwrap_or(0);
            s.play_queue = StoredPlayQueue {
                ids,
                current,
                position,
            };
            s.play_queue_saves += 1;
            MockResponse::json(200, subsonic_ok(json!({})))
        }
        "stream" => handle_stream(&mut s, &param, headers),
        _ => MockResponse::json(200, subsonic_failed(70, "The endpoint is not known")),
    }
}

fn handle_stream(
    s: &mut ServerState,
    param: &dyn Fn(&str) -> String,
    headers: &HashMap<String, String>,
) -> MockResponse {
    let id = param("id");
    let format = param("format");
    let max_bit_rate = param("maxBitRate").parse::<i32>().unwrap_or(0);
    let estimate = param("estimateContentLength") == "true";
    let range_hdr = headers.get("range").cloned().unwrap_or_default();
    let if_range = headers.get("if-range").cloned().unwrap_or_default();

    let call = StreamCall {
        song_id: id.clone(),
        format: format.clone(),
        max_bit_rate,
        estimate_content_length: estimate,
        range: range_hdr.clone(),
        if_range: if_range.clone(),
        status: 200,
    };

    let record = |s: &mut ServerState, resp: MockResponse| -> MockResponse {
        let mut call = call.clone();
        call.status = resp.status;
        s.stream_calls.push(call);
        resp
    };

    if s.fail_next_streams > 0 || s.failing_songs.contains(&id) {
        if s.fail_next_streams > 0 {
            s.fail_next_streams -= 1;
        }
        return record(s, MockResponse::json(500, b"Internal error".to_vec()));
    }
    if !s.knows(&id) || !id.starts_with('s') {
        return record(
            s,
            MockResponse::json(200, subsonic_failed(70, "Media file not found")),
        );
    }
    if s.error_body_songs.contains(&id) {
        return record(
            s,
            MockResponse::json(200, subsonic_failed(0, "Transcoding failed")),
        );
    }

    let transcode = max_bit_rate > 0 || (!format.is_empty() && format != "raw");
    let original = s.file_of(&id);
    let body = if transcode {
        transcode_of(&original, if max_bit_rate > 0 { max_bit_rate } else { 320 })
    } else {
        original
    };

    let cut_after = if let Some(cut) = s.stream_cuts.get(&id).cloned() {
        if cut.once {
            s.stream_cuts.remove(&id);
        }
        Some(cut.bytes)
    } else {
        None
    };

    let content_type = if transcode {
        match format.as_str() {
            "opus" => "audio/ogg",
            "aac" => "audio/aac",
            _ => "audio/mpeg",
        }
    } else {
        "audio/flac"
    }
    .to_owned();

    if transcode && !s.transcode_seekable && !estimate {
        return record(
            s,
            MockResponse {
                status: 200,
                content_type,
                headers: Vec::new(),
                body,
                no_length: true,
                cut_after,
            },
        );
    }

    let updated = s
        .song_updated_at
        .get(&id)
        .map(String::as_str)
        .unwrap_or(DEFAULT_UPDATED_AT);
    let last_modified = http_date(updated).to_owned();
    let mut resp_headers = vec![
        ("Accept-Ranges".to_owned(), "bytes".to_owned()),
        ("Last-Modified".to_owned(), last_modified.clone()),
    ];

    if !range_hdr.starts_with("bytes=") || (!if_range.is_empty() && if_range != last_modified) {
        return record(
            s,
            MockResponse {
                status: 200,
                content_type,
                headers: resp_headers,
                body,
                no_length: false,
                cut_after,
            },
        );
    }

    let total = body.len();
    let spec = &range_hdr["bytes=".len()..];
    let parsed = spec.split_once('-').and_then(|(start_s, end_s)| {
        let first = start_s.parse::<usize>().ok()?;
        let last = if end_s.is_empty() {
            total.saturating_sub(1)
        } else {
            end_s.parse::<usize>().ok()?.min(total.saturating_sub(1))
        };
        Some((first, last))
    });
    let Some((first, last)) = parsed.filter(|&(f, _)| f < total) else {
        resp_headers.push(("Content-Range".to_owned(), format!("bytes */{total}")));
        return record(
            s,
            MockResponse {
                status: 416,
                content_type,
                headers: resp_headers,
                body: Vec::new(),
                no_length: false,
                cut_after: None,
            },
        );
    };

    resp_headers.push((
        "Content-Range".to_owned(),
        format!("bytes {first}-{last}/{total}"),
    ));
    record(
        s,
        MockResponse {
            status: 206,
            content_type,
            headers: resp_headers,
            body: body[first..=last].to_vec(),
            no_length: false,
            cut_after,
        },
    )
}

pub struct Fixture {
    pub server: MockNavidrome,
    pub dir: TempDir,
    pub transport: Arc<ApiTransport>,
    pub library: Arc<LibraryHandle>,
    pub client: Arc<SubsonicClient>,
    pub paths: Arc<TestPaths>,
    pub runtime: Arc<TokioRuntime>,
    pub lyrics: Arc<TestLyricsFetcher>,
}

impl Fixture {
    pub async fn new(songs_per_album: i32, albums: i32) -> Self {
        let server = MockNavidrome::start_new(albums, songs_per_album).await;
        let dir = TempDir::new().unwrap();
        let handle = tokio::runtime::Handle::current();
        let runtime = Arc::new(TokioRuntime::new(handle.clone()));
        let reqwest_transport = Arc::new(ReqwestTransport::new(handle).unwrap());
        let transport = ApiTransport::new(reqwest_transport);
        let profile = ServerProfile {
            base_url: server.url(),
            user_name: USER.to_owned(),
            ..ServerProfile::default()
        };
        let client = Arc::new(SubsonicClient::new(
            profile,
            PASSWORD,
            Arc::clone(&transport),
        ));
        client.detect_capabilities().await;
        let library = Arc::new(LibraryHandle::open_in_memory().unwrap());
        let paths = Arc::new(TestPaths::in_dir(dir.path()));
        let lyrics = Arc::new(TestLyricsFetcher::new(Arc::clone(&client)));
        Self {
            server,
            dir,
            transport,
            library,
            client,
            paths,
            runtime,
            lyrics,
        }
    }

    pub fn root(&self) -> String {
        PathBuf::from(self.dir.path())
            .join("offline")
            .to_string_lossy()
            .into_owned()
    }

    pub fn profile_id() -> &'static str {
        "profile-1"
    }

    pub fn file(&self, song_id: &str) -> Option<OfflineFile> {
        let sid = song_id.to_owned();
        self.library
            .run_blocking(move |lib| OfflineStore::new(lib).file(&sid).ok().flatten())
            .flatten()
    }

    pub fn offline<R: Send + 'static>(
        &self,
        f: impl FnOnce(&OfflineStore<'_>) -> R + Send + 'static,
    ) -> R {
        self.library
            .run_blocking(move |lib| {
                let store = OfflineStore::new(lib);
                f(&store)
            })
            .expect("library worker")
    }

    pub fn song_of(&self, id: &str) -> Song {
        let s = self.server.state.lock().unwrap();
        Song {
            id: id.to_owned(),
            title: format!("Title {id}"),
            album_id: "al0-0".to_owned(),
            album_name: "Album".to_owned(),
            artist_id: "ar0".to_owned(),
            artist_name: "Artist".to_owned(),
            suffix: s
                .song_suffixes
                .get(id)
                .cloned()
                .unwrap_or_else(|| "flac".to_owned()),
            size: s.song_sizes.get(id).copied().unwrap_or(30_000_000),
            duration_ms: 200_000,
            cover_art_id: format!("mf-{id}"),
            updated_at: s
                .song_updated_at
                .get(id)
                .cloned()
                .unwrap_or_else(|| DEFAULT_UPDATED_AT.to_owned()),
            ..Song::default()
        }
    }

    pub fn pin_album(&self, song_ids: &[String]) {
        let songs: Vec<Song> = song_ids.iter().map(|id| self.song_of(id)).collect();
        let ids_clone = song_ids.to_vec();
        self.library
            .run_blocking(move |lib| {
                lib.upsert_songs(&songs, 1).unwrap();
                OfflineStore::new(lib)
                    .pin(PinKind::Album, "al0-0", "Album", "al-al0-0", &ids_clone)
                    .unwrap();
            })
            .unwrap();
    }

    pub fn song_ids(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("s0-0-{i}")).collect()
    }
}

pub async fn wait_for<F, Fut>(mut cond: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while tokio::time::Instant::now() < deadline {
        if cond().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    cond().await
}

pub async fn wait_sync<F: FnMut() -> bool>(mut cond: F) -> bool {
    wait_for(|| {
        let ok = cond();
        async move { ok }
    })
    .await
}
