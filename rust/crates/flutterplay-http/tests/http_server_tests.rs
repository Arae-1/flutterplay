// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit and integration tests for `flutterplay-http`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flutterplay_core::{
    Core, CoreConfig, EqualizerState, ListDiff, Notice, NoticeCode, OfflineKind, OfflineState,
    Platform, PlayOrderEntry, PlayerState, ReplayGainMode, ReplayGainSettings, ScrobbleState,
    SessionPhase, SessionState, SleepTimerMode, SleepTimerState, Update, system_tracker_clock,
};
use flutterplay_platform::{
    AudioDeviceInfo, AudioOutputSettings, AudioPlayer, BoxFuture, EqSettings, LoadRequest, Paths,
    PlayerCaps, PlayerEvents, SecretError, SecretStore, StreamInfo,
};
use flutterplay_queue::{QueueCode, QueueEntry};
use flutterplay_types::Song;
use futures_util::StreamExt;
use serde_json::Value;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

use flutterplay_http::auth::constant_time_eq;
use flutterplay_http::{ApiSnapshot, HttpServerConfig, HttpServerHandle, WebUiAssets};

struct MemorySecrets(Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let value = self.0.lock().expect("lock").get(key).cloned();
        Box::pin(async move { Ok(value) })
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        self.0
            .lock()
            .expect("lock")
            .insert(key.to_owned(), secret.to_owned());
        Box::pin(async { Ok(()) })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        self.0.lock().expect("lock").remove(key);
        Box::pin(async { Ok(()) })
    }
}

struct TempPaths(std::path::PathBuf);

impl Paths for TempPaths {
    fn data_dir(&self) -> String {
        self.0.join("data").display().to_string()
    }
    fn cache_dir(&self) -> String {
        self.0.join("cache").display().to_string()
    }
    fn config_dir(&self) -> String {
        self.0.join("config").display().to_string()
    }
    fn download_dir(&self) -> String {
        self.0.join("downloads").display().to_string()
    }
}

struct SilentPlayer {
    output: Mutex<AudioOutputSettings>,
}

impl SilentPlayer {
    fn new() -> Self {
        Self {
            output: Mutex::new(AudioOutputSettings {
                device: "auto".to_owned(),
                exclusive: false,
                gapless: true,
            }),
        }
    }
}

impl AudioPlayer for SilentPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }
    fn load(&self, _req: LoadRequest) {}
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
    fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        vec![
            AudioDeviceInfo {
                name: "auto".to_owned(),
                description: "Autoselect device".to_owned(),
            },
            AudioDeviceInfo {
                name: "alsa/hw:0,0".to_owned(),
                description: "USB DAC".to_owned(),
            },
        ]
    }
    fn audio_output_settings(&self) -> AudioOutputSettings {
        self.output.lock().expect("lock").clone()
    }
    fn set_audio_device(&self, device: &str) {
        let mut guard = self.output.lock().expect("lock");
        guard.device = if device.is_empty() {
            "auto".to_owned()
        } else {
            device.to_owned()
        };
    }
    fn set_audio_exclusive(&self, enabled: bool) {
        self.output.lock().expect("lock").exclusive = enabled;
    }
    fn set_gapless_audio(&self, enabled: bool) {
        self.output.lock().expect("lock").gapless = enabled;
    }
}

fn start_test_core() -> (TempDir, Core) {
    let dir = TempDir::new().expect("tempdir");
    let platform = Platform {
        paths: Arc::new(TempPaths(dir.path().to_path_buf())),
        secrets: Arc::new(MemorySecrets(Mutex::default())),
        player: Box::new(|_events: Arc<dyn PlayerEvents>| Arc::new(SilentPlayer::new())),
        secondary_player: None,
        transport: None,
        group: None,
        tracker_clock: system_tracker_clock(),
        sleep_clock: system_tracker_clock(),
    };
    let (core, _updates) = Core::start(CoreConfig::default(), platform);
    (dir, core)
}

fn sample_song(id: &str, title: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: title.to_owned(),
        album_id: "alb-1".to_owned(),
        album_name: "Album One".to_owned(),
        artist_id: "art-1".to_owned(),
        artist_name: "Artist One".to_owned(),
        duration_ms: 180_000,
        ..Song::default()
    }
}

async fn send_raw_http(
    addr: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, HashMap<String, String>, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).await.expect("write");
    stream.flush().await.expect("flush");

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body_out) = text.split_once("\r\n\r\n").expect("http response split");
    let mut lines = head.lines();
    let status_line = lines.next().expect("status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .expect("u16");
    let mut resp_headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            resp_headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    (status, resp_headers, body_out.to_owned())
}

#[test]
fn constant_time_comparison_works() {
    assert!(constant_time_eq(b"secret", b"secret"));
    assert!(!constant_time_eq(b"secret", b"secreT"));
    assert!(!constant_time_eq(b"secret", b"short"));
    assert!(constant_time_eq(b"", b""));
}

#[test]
fn api_snapshot_applies_queue_list_diffs_and_emits_ws_events() {
    let mut snap = ApiSnapshot::default();
    let e1 = QueueEntry {
        id: 1,
        song: sample_song("s1", "One"),
    };
    let e2 = QueueEntry {
        id: 2,
        song: sample_song("s2", "Two"),
    };
    let e3 = QueueEntry {
        id: 3,
        song: sample_song("s3", "Three"),
    };

    let ev = snap
        .apply_update(&Update::Queue(ListDiff::Reset(vec![
            e1.clone(),
            e2.clone(),
        ])))
        .expect("queue reset");
    let json = serde_json::to_value(&ev).expect("json");
    assert_eq!(json["event"], "queue");
    assert_eq!(snap.queue.len(), 2);

    snap.apply_update(&Update::Queue(ListDiff::Insert {
        at: 1,
        items: vec![e3.clone()],
    }));
    assert_eq!(
        snap.queue.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![1, 3, 2]
    );

    snap.apply_update(&Update::Queue(ListDiff::Move {
        from: 0,
        to: 2,
        count: 1,
    }));
    assert_eq!(
        snap.queue.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![3, 2, 1]
    );

    snap.apply_update(&Update::Queue(ListDiff::Remove { at: 1, count: 1 }));
    assert_eq!(
        snap.queue.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![3, 1]
    );

    let mut updated_e3 = e3.clone();
    updated_e3.song.title = "Three Edited".to_owned();
    snap.apply_update(&Update::Queue(ListDiff::Change {
        at: 0,
        item: updated_e3,
    }));
    assert_eq!(snap.queue[0].song.title, "Three Edited");

    let events = vec![
        Update::Session(SessionState {
            phase: SessionPhase::Ready,
            ..SessionState::default()
        }),
        Update::Player(PlayerState {
            playing: true,
            volume: 80,
            ..PlayerState::default()
        }),
        Update::PlayBegan(sample_song("s1", "One")),
        Update::PlayEnded,
        Update::Seeked(5000),
        Update::StreamInfo(StreamInfo {
            codec: "flac".to_owned(),
            bit_rate: 900_000,
            sample_rate: 44100,
            channels: 2,
        }),
        Update::QueueOrder(vec![3, 1]),
        Update::PlayOrder(vec![PlayOrderEntry {
            id: 3,
            playable: true,
        }]),
        Update::Equalizer(EqualizerState::default()),
        Update::ReplayGain(ReplayGainSettings {
            mode: ReplayGainMode::Track,
            ..ReplayGainSettings::default()
        }),
        Update::SleepTimer(SleepTimerState {
            mode: SleepTimerMode::Time,
            remaining_seconds: 300,
            fading: false,
            last_minutes: 5,
            time_available: true,
            end_available: true,
        }),
        Update::SleepTimerFinished,
        Update::Scrobble(ScrobbleState {
            enabled: true,
            private_mode: false,
            pending_count: 2,
            error: None,
            accounts: Vec::new(),
        }),
        Update::Offline(OfflineState {
            kind: OfflineKind::Manual,
            probing: false,
        }),
        Update::Downloads(Default::default()),
        Update::LibraryChanged { revision: 42 },
        Update::Notice(Notice {
            code: NoticeCode::SongsSkipped,
            detail: "2".to_owned(),
        }),
    ];

    let names: Vec<String> = events
        .iter()
        .filter_map(|u| snap.apply_update(u))
        .map(|ev| {
            serde_json::to_value(&ev).expect("json")["event"]
                .as_str()
                .expect("str")
                .to_owned()
        })
        .collect();

    assert_eq!(
        names,
        vec![
            "session",
            "player",
            "play_began",
            "play_ended",
            "seeked",
            "stream_info",
            "queue_order",
            "play_order",
            "equalizer",
            "replay_gain",
            "sleep_timer",
            "sleep_timer_finished",
            "scrobble",
            "offline",
            "downloads",
            "library_changed",
            "notice",
        ]
    );
}

#[tokio::test]
async fn rest_auth_cors_and_endpoints_work_over_tcp() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "top-secret".to_owned(),
        cors_enabled: true,
        webui_assets: None,
    });
    assert!(status.running);
    assert!(status.bound_address.starts_with("127.0.0.1:"));
    let addr = status.bound_address.clone();

    // Unauthenticated health check succeeds.
    let (code, headers, body) = send_raw_http(&addr, "GET", "/api/v1/health", &[], "").await;
    assert_eq!(code, 200);
    assert_eq!(
        headers
            .get("access-control-allow-origin")
            .map(String::as_str),
        Some("*")
    );
    let health: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(health["ok"], true);
    assert_eq!(health["auth_required"], true);

    // CORS preflight OPTIONS returns 204.
    let (code, headers, _) = send_raw_http(&addr, "OPTIONS", "/api/v1/status", &[], "").await;
    assert_eq!(code, 204);
    assert_eq!(
        headers
            .get("access-control-allow-origin")
            .map(String::as_str),
        Some("*")
    );

    // Missing or invalid token returns 401.
    let (code, _, _) = send_raw_http(&addr, "GET", "/api/v1/status", &[], "").await;
    assert_eq!(code, 401);
    let (code, _, _) = send_raw_http(
        &addr,
        "GET",
        "/api/v1/status",
        &[("Authorization", "Bearer wrong")],
        "",
    )
    .await;
    assert_eq!(code, 401);

    // Bearer token & query token both succeed.
    let (code, _, body) = send_raw_http(
        &addr,
        "GET",
        "/api/v1/status",
        &[("Authorization", "Bearer top-secret")],
        "",
    )
    .await;
    assert_eq!(code, 200);
    let status_json: Value = serde_json::from_str(&body).expect("json");
    assert!(status_json.get("player").is_some());

    let (code, _, _) =
        send_raw_http(&addr, "GET", "/api/v1/player?token=top-secret", &[], "").await;
    assert_eq!(code, 200);

    // Populate queue in snapshot and test queue share + queue delete + queue endpoints.
    handle.apply_update(&Update::Queue(ListDiff::Reset(vec![
        QueueEntry {
            id: 10,
            song: sample_song("song-a", "Alpha"),
        },
        QueueEntry {
            id: 11,
            song: sample_song("song-b", "Beta"),
        },
    ])));

    let auth = [("Authorization", "Bearer top-secret")];
    let (code, _, body) = send_raw_http(&addr, "GET", "/api/v1/queue/share", &auth, "").await;
    assert_eq!(code, 200);
    let share_json: Value = serde_json::from_str(&body).expect("json");
    let shared_code = share_json["code"].as_str().expect("code");
    let decoded = QueueCode::decode(shared_code).expect("decode");
    assert_eq!(decoded.ids, vec!["song-a", "song-b"]);

    // Player & audio control endpoints.
    for (method, path, payload) in [
        ("POST", "/api/v1/player/play", ""),
        ("POST", "/api/v1/player/pause", ""),
        ("POST", "/api/v1/player/toggle", ""),
        ("POST", "/api/v1/player/stop", ""),
        ("POST", "/api/v1/player/next", ""),
        ("POST", "/api/v1/player/previous", ""),
        ("POST", "/api/v1/player/seek", r#"{"position_ms":15000}"#),
        ("PUT", "/api/v1/player/volume", r#"{"volume":65}"#),
        ("PUT", "/api/v1/player/speed", r#"{"speed":1.25}"#),
        (
            "PUT",
            "/api/v1/player/modes",
            r#"{"shuffle":true,"repeat":"all"}"#,
        ),
        ("PUT", "/api/v1/player/crossfade", r#"{"seconds":3}"#),
        ("POST", "/api/v1/sleep-timer", r#"{"minutes":15}"#),
        ("DELETE", "/api/v1/sleep-timer", ""),
        (
            "POST",
            "/api/v1/queue/play",
            r#"{"song_ids":["song-a"],"start":0}"#,
        ),
        ("POST", "/api/v1/queue/append", r#"{"song_ids":["song-b"]}"#),
        (
            "POST",
            "/api/v1/queue/play-next",
            r#"{"song_ids":["song-b"]}"#,
        ),
        ("POST", "/api/v1/queue/play-index", r#"{"index":0}"#),
        ("POST", "/api/v1/queue/0/play", ""),
        ("POST", "/api/v1/queue/move", r#"{"from":0,"to":1}"#),
        ("DELETE", "/api/v1/queue/0", ""),
        ("POST", "/api/v1/queue/remove", r#"{"entry_ids":[11]}"#),
        ("DELETE", "/api/v1/queue", ""),
        ("PUT", "/api/v1/equalizer", r#"{"enabled":true}"#),
        ("PUT", "/api/v1/replay-gain", r#"{"mode":"track"}"#),
        ("PUT", "/api/v1/offline/mode", r#"{"offline":false}"#),
        (
            "POST",
            "/api/v1/star",
            r#"{"kind":"song","id":"song-a","starred":true}"#,
        ),
        ("POST", "/api/v1/rate", r#"{"song_id":"song-a","rating":5}"#),
    ] {
        let (code, _, _) = send_raw_http(&addr, method, path, &auth, payload).await;
        assert_eq!(code, 200, "expected 200 for {method} {path}");
    }

    // Reconfigure to disabled stops the server cleanly.
    let stopped = handle.reconfigure(HttpServerConfig::default());
    assert!(!stopped.running);
    assert!(stopped.bound_address.is_empty());

    core.shutdown().await;
}

#[tokio::test]
async fn websocket_delivers_snapshot_and_live_events() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "ws-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();

    // Unauthorized WebSocket connection fails with 401.
    let bad_url = format!("ws://{addr}/api/v1/ws?token=wrong");
    assert!(tokio_tungstenite::connect_async(&bad_url).await.is_err());

    // Authorized WebSocket connection receives initial snapshot and subsequent updates.
    let ok_url = format!("ws://{addr}/api/v1/ws?token=ws-secret");
    let (mut ws, _) = tokio_tungstenite::connect_async(&ok_url)
        .await
        .expect("ws connect");

    let first = ws.next().await.expect("first msg").expect("ok");
    let Message::Text(text) = first else {
        panic!("expected text message");
    };
    let val: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(val["event"], "snapshot");

    handle.apply_update(&Update::Seeked(42_000));
    let second = ws.next().await.expect("second msg").expect("ok");
    let Message::Text(text2) = second else {
        panic!("expected text message");
    };
    let val2: Value = serde_json::from_str(&text2).expect("json");
    assert_eq!(val2["event"], "seeked");
    assert_eq!(val2["data"]["position_ms"], 42_000);

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn web_remote_routes_are_not_served() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "remote-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();

    let (code, _, _) = send_raw_http(&addr, "GET", "/", &[], "").await;
    assert_eq!(code, 401, "expected 401 for unauthenticated GET /");

    for path in ["/", "/index.html", "/style.css", "/app.js"] {
        let (code, _, _) = send_raw_http(
            &addr,
            "GET",
            path,
            &[("Authorization", "Bearer remote-secret")],
            "",
        )
        .await;
        assert_eq!(code, 404, "expected 404 for authorized GET {path}");
    }

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn audio_device_endpoints_list_and_update() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "audio-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();
    let auth = [("Authorization", "Bearer audio-secret")];

    let (code, _, body) = send_raw_http(&addr, "GET", "/api/v1/audio/devices", &auth, "").await;
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(parsed["active_device"], "auto");
    assert_eq!(parsed["exclusive"], false);
    assert_eq!(parsed["gapless"], true);
    assert_eq!(parsed["devices"].as_array().expect("devices").len(), 2);
    assert_eq!(parsed["devices"][1]["name"], "alsa/hw:0,0");

    let (code, _, body) = send_raw_http(
        &addr,
        "PUT",
        "/api/v1/audio/device",
        &auth,
        r#"{"device":"alsa/hw:0,0","exclusive":true,"gapless":false}"#,
    )
    .await;
    assert_eq!(code, 200);
    let updated: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(updated["active_device"], "alsa/hw:0,0");
    assert_eq!(updated["exclusive"], true);
    assert_eq!(updated["gapless"], false);

    // Empty body should fail with 400.
    let (code, _, _) = send_raw_http(&addr, "PUT", "/api/v1/audio/device", &auth, "{}").await;
    assert_eq!(code, 400);

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn profile_and_session_connect_endpoints() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "session-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();
    let auth = [("Authorization", "Bearer session-secret")];

    let (code, _, body) = send_raw_http(&addr, "GET", "/api/v1/profiles", &auth, "").await;
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).expect("json");
    assert!(parsed["profiles"].as_array().expect("profiles").is_empty());

    let (code, _, _) = send_raw_http(
        &addr,
        "POST",
        "/api/v1/profiles/login",
        &auth,
        r#"{"url":"","user_name":"alice","password":"pw"}"#,
    )
    .await;
    assert_eq!(code, 400);

    let (code, _, body) = send_raw_http(
        &addr,
        "POST",
        "/api/v1/session/connect",
        &auth,
        r#"{"name":"Home","url":"https://music.example.com","user_name":"alice","password":"pw"}"#,
    )
    .await;
    assert_eq!(code, 200);
    let ok_json: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(ok_json["ok"], true);

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn webui_assets_serves_static_files_without_auth() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let assets = WebUiAssets::new(|path| match path {
        "index.html" => Some(("", b"<html><body>WebUI</body></html>")),
        "style.css" => Some(("", b"body { color: #fff; }")),
        "app.js" => Some(("", b"console.log('ok');")),
        "icon.svg" => Some(("", b"<svg></svg>")),
        "manifest.json" => Some(("", b"{\"name\":\"flutterplay\"}")),
        _ => None,
    });
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "ui-secret".to_owned(),
        cors_enabled: false,
        webui_assets: Some(assets),
    });
    assert!(status.running);
    let addr = status.bound_address.clone();

    let (code, headers, body) = send_raw_http(&addr, "GET", "/", &[], "").await;
    assert_eq!(code, 200);
    assert_eq!(
        headers.get("content-type").map(String::as_str),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(body, "<html><body>WebUI</body></html>");

    for (path, expected_ct) in [
        ("/index.html", "text/html; charset=utf-8"),
        ("/style.css", "text/css; charset=utf-8"),
        ("/app.js", "application/javascript; charset=utf-8"),
        ("/icon.svg", "image/svg+xml"),
        ("/manifest.json", "application/json; charset=utf-8"),
    ] {
        let (code, headers, _) = send_raw_http(&addr, "GET", path, &[], "").await;
        assert_eq!(code, 200, "GET {path}");
        assert_eq!(
            headers.get("content-type").map(String::as_str),
            Some(expected_ct),
            "content-type for {path}"
        );
    }

    let (code, headers, body) = send_raw_http(&addr, "HEAD", "/app.js", &[], "").await;
    assert_eq!(code, 200);
    assert_eq!(
        headers.get("content-type").map(String::as_str),
        Some("application/javascript; charset=utf-8")
    );
    assert!(body.is_empty());

    let (code, _, _) = send_raw_http(&addr, "GET", "/missing.txt", &[], "").await;
    assert_eq!(code, 404);

    // API endpoints still require bearer auth.
    let (code, _, _) = send_raw_http(&addr, "GET", "/api/v1/status", &[], "").await;
    assert_eq!(code, 401);

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn library_sync_accepts_default_query_and_body_force() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "sync-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();
    let auth = [("Authorization", "Bearer sync-secret")];

    for (path, body) in [
        ("/api/v1/library/sync", ""),
        ("/api/v1/library/sync?force=false", ""),
        ("/api/v1/library/sync", r#"{"force":false}"#),
    ] {
        let (code, _, resp) = send_raw_http(&addr, "POST", path, &auth, body).await;
        assert_eq!(code, 200, "POST {path}");
        let v: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(v["ok"], true);
        assert!(v["command_id"].as_u64().unwrap_or(0) > 0);
    }

    let (code, _, _) = send_raw_http(&addr, "POST", "/api/v1/library/sync", &auth, "{bad").await;
    assert_eq!(code, 400);

    handle.shutdown();
    core.shutdown().await;
}

#[tokio::test]
async fn scrobble_account_endpoints_enforce_auth_and_validate_inputs() {
    let (_dir, core) = start_test_core();
    let handle = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = handle.reconfigure(HttpServerConfig {
        enabled: true,
        lan: false,
        port: 0,
        token: "scrobble-secret".to_owned(),
        cors_enabled: false,
        webui_assets: None,
    });
    assert!(status.running);
    let addr = status.bound_address.clone();
    let auth = [("Authorization", "Bearer scrobble-secret")];

    let (code, _, _) = send_raw_http(&addr, "GET", "/api/v1/scrobble/accounts", &[], "").await;
    assert_eq!(code, 401);

    let (code, _, body) = send_raw_http(&addr, "GET", "/api/v1/scrobble/accounts", &auth, "").await;
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).expect("json");
    assert!(parsed["accounts"].as_array().expect("accounts").is_empty());

    let (code, _, _) =
        send_raw_http(&addr, "POST", "/api/v1/scrobble/accounts", &auth, "{bad").await;
    assert_eq!(code, 400);

    let (code, _, _) = send_raw_http(
        &addr,
        "POST",
        "/api/v1/scrobble/accounts",
        &auth,
        r#"{"user_name":"extra","password":"secret"}"#,
    )
    .await;
    assert_eq!(code, 503);

    let (code, _, _) = send_raw_http(
        &addr,
        "PATCH",
        "/api/v1/scrobble/accounts/missing",
        &auth,
        "{bad",
    )
    .await;
    assert_eq!(code, 400);

    let (code, _, _) = send_raw_http(
        &addr,
        "PATCH",
        "/api/v1/scrobble/accounts/missing",
        &auth,
        r#"{"enabled":false}"#,
    )
    .await;
    assert_eq!(code, 404);

    let (code, _, body) = send_raw_http(
        &addr,
        "DELETE",
        "/api/v1/scrobble/accounts/missing",
        &auth,
        "",
    )
    .await;
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(parsed["ok"], true);

    handle.shutdown();
    core.shutdown().await;
}
