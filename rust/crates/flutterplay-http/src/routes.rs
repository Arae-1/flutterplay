// SPDX-License-Identifier: GPL-3.0-or-later
//! REST API router and endpoint handlers under `/api/v1/`.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use bytes::Bytes;
use flutterplay_core::{
    Command, Core, CoreError, EqSettings, ErrorCode, HOME_LIST_SIZE, LyricsRequest, PageRequest,
};
use flutterplay_playback::built_in_equalizer_presets;
use flutterplay_queue::QueueCode;
use flutterplay_store::{LibraryEntity, LibraryQuery, SortSpec};
use flutterplay_types::ErrorKind;
use http::header::CONTENT_TYPE;
use http::{HeaderValue, Method, Request, Response, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::auth::{
    apply_cors_headers, is_authorized, json_error, json_response, no_content_response,
    unauthorized_response,
};
use crate::dto::{
    AlbumDto, ArtistDto, ArtistInfoViewDto, EqualizerPresetDto, EqualizerStateDto, GenreDto,
    HomeAlbumsDto, InternetRadioStationDto, ListeningStatsReportDto, LyricsResultDto,
    OfflineSnapshotDto, OfflineStateDto, PageDto, PlayHistoryEntryDto, PlayOrderEntryDto,
    PlayerStateDto, PlaylistDto, QueueEntryDto, ReplayGainSettingsDto, ScrobbleAccountDto,
    SearchResultsDto, SessionStateDto, SleepTimerStateDto, SongDto, StreamInfoDto,
    parse_item_kind, parse_repeat_mode, parse_replay_gain_mode, parse_shuffle_style,
    parse_sleep_timer_mode,
};
use crate::server::WebUiAssets;
use crate::state::{ApiSnapshot, ApiSnapshotDto};

/// Shared context passed to route handlers.
#[derive(Clone)]
pub struct RouterContext {
    pub core: Core,
    pub snapshot: Arc<RwLock<ApiSnapshot>>,
    pub token: Arc<RwLock<String>>,
    pub cors_enabled: Arc<RwLock<bool>>,
    pub webui_assets: Arc<RwLock<Option<WebUiAssets>>>,
}

#[derive(Serialize)]
struct OkResponse {
    ok: bool,
    command_id: u64,
}

fn send_cmd(core: &Core, command: Command) -> Response<Bytes> {
    let id = core.send(command);
    json_response(
        StatusCode::OK,
        &OkResponse {
            ok: true,
            command_id: id.0,
        },
    )
}

fn send_cmds(core: &Core, commands: Vec<Command>) -> Response<Bytes> {
    let mut last_id = 0;
    for cmd in commands {
        last_id = core.send(cmd).0;
    }
    json_response(
        StatusCode::OK,
        &OkResponse {
            ok: true,
            command_id: last_id,
        },
    )
}

#[allow(clippy::result_large_err)]
fn parse_json<T: DeserializeOwned>(body: &[u8]) -> Result<T, Response<Bytes>> {
    serde_json::from_slice(body)
        .map_err(|err| json_error(StatusCode::BAD_REQUEST, format!("invalid json: {err}")))
}

fn parse_query_map(query: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(q) = query {
        for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
            map.insert(k.into_owned(), v.into_owned());
        }
    }
    map
}

fn query_i32(params: &HashMap<String, String>, key: &str, default: i32) -> i32 {
    params
        .get(key)
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(default)
}

fn query_i64(params: &HashMap<String, String>, key: &str, default: i64) -> i64 {
    params
        .get(key)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(default)
}

fn query_bool(params: &HashMap<String, String>, key: &str, default: bool) -> bool {
    params
        .get(key)
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(default)
}

fn build_library_query(entity: LibraryEntity, params: &HashMap<String, String>) -> LibraryQuery {
    let sort_field = params.get("sort").cloned().unwrap_or_default();
    let descending = query_bool(params, "desc", false);
    LibraryQuery {
        entity,
        sort: SortSpec::new(sort_field, descending),
        album_id: params.get("album_id").cloned().unwrap_or_default(),
        artist_id: params.get("artist_id").cloned().unwrap_or_default(),
        genre: params.get("genre").cloned().unwrap_or_default(),
        playlist_id: params.get("playlist_id").cloned().unwrap_or_default(),
        playlist_owner: params.get("playlist_owner").cloned().unwrap_or_default(),
        shared_playlists_only: query_bool(params, "shared_playlists_only", false),
        starred_only: query_bool(params, "starred_only", false),
        playable_only: query_bool(params, "playable_only", false),
        text: params
            .get("q")
            .or_else(|| params.get("query"))
            .cloned()
            .unwrap_or_default(),
    }
}

fn build_page_request(params: &HashMap<String, String>) -> PageRequest {
    PageRequest {
        offset: query_i32(params, "offset", 0).max(0),
        limit: query_i32(params, "limit", 50).clamp(1, 500),
    }
}

fn decode_segment(segment: &str) -> String {
    let mut bytes = Vec::with_capacity(segment.len());
    let raw = segment.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && i + 2 < raw.len()
            && let Ok(hex) = std::str::from_utf8(&raw[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            bytes.push(val);
            i += 3;
            continue;
        }
        bytes.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn core_error_response(err: &CoreError) -> Response<Bytes> {
    let status = match err.code {
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::ServerInputInvalid | ErrorCode::PasswordMissing => StatusCode::BAD_REQUEST,
        ErrorCode::NoServer | ErrorCode::Offline => StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::Api(ErrorKind::Auth) | ErrorCode::Api(_) => StatusCode::BAD_GATEWAY,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    json_error(status, format!("{:?}: {}", err.code, err.detail))
}

fn detect_image_content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}

fn read_snapshot(ctx: &RouterContext) -> ApiSnapshot {
    ctx.snapshot
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Route an HTTP request to `/api/v1/*`, enforcing auth and CORS.
pub async fn handle_http_request(ctx: &RouterContext, req: Request<Bytes>) -> Response<Bytes> {
    let cors_enabled = *ctx.cors_enabled.read().unwrap_or_else(|e| e.into_inner());
    let mut response = if *req.method() == Method::OPTIONS {
        no_content_response()
    } else {
        dispatch_request(ctx, req).await
    };
    apply_cors_headers(&mut response, cors_enabled);
    response
}

async fn dispatch_request(ctx: &RouterContext, req: Request<Bytes>) -> Response<Bytes> {
    let method = req.method().clone();
    let uri = req.uri().clone();
    let path = uri.path();
    let token = ctx.token.read().unwrap_or_else(|e| e.into_inner()).clone();

    if method == Method::GET && path == "/api/v1/health" {
        #[derive(Serialize)]
        struct HealthResponse {
            ok: bool,
            version: &'static str,
            auth_required: bool,
        }
        return json_response(
            StatusCode::OK,
            &HealthResponse {
                ok: true,
                version: env!("CARGO_PKG_VERSION"),
                auth_required: !token.is_empty(),
            },
        );
    }

    if !path.starts_with("/api/") && (method == Method::GET || method == Method::HEAD) {
        let assets = ctx
            .webui_assets
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(assets) = assets {
            return serve_webui_asset(&assets, &method, path);
        }
    }

    if !is_authorized(&token, req.headers(), &uri) {
        return unauthorized_response();
    }

    let Some(subpath) = path.strip_prefix("/api/v1") else {
        return json_error(StatusCode::NOT_FOUND, "not found");
    };
    let params = parse_query_map(uri.query());
    let body = req.into_body();
    let segments: Vec<&str> = subpath.trim_start_matches('/').split('/').collect();

    match (method, segments.as_slice()) {
        (Method::GET, ["status"]) => {
            json_response(StatusCode::OK, &ApiSnapshotDto::from(&read_snapshot(ctx)))
        }
        (Method::GET, ["player"]) => handle_get_player(ctx),
        (Method::POST, ["player", "play"]) => send_cmd(&ctx.core, Command::Resume),
        (Method::POST, ["player", "pause"]) => send_cmd(&ctx.core, Command::Pause),
        (Method::POST, ["player", "toggle"]) => send_cmd(&ctx.core, Command::TogglePlayPause),
        (Method::POST, ["player", "stop"]) => send_cmd(&ctx.core, Command::Stop),
        (Method::POST, ["player", "next"]) => send_cmd(&ctx.core, Command::Next),
        (Method::POST, ["player", "previous"]) => send_cmd(&ctx.core, Command::Previous),
        (Method::POST, ["player", "seek"]) => handle_seek(&ctx.core, &body),
        (Method::PUT, ["player", "volume"]) => handle_volume(&ctx.core, &body),
        (Method::PUT, ["player", "speed"]) => handle_speed(&ctx.core, &body),
        (Method::PUT, ["player", "modes"]) => handle_modes(&ctx.core, &body),
        (Method::PUT, ["player", "crossfade"]) => handle_crossfade(&ctx.core, &body),

        (Method::GET, ["sleep-timer"]) => {
            let snap = read_snapshot(ctx);
            json_response(StatusCode::OK, &SleepTimerStateDto::from(&snap.sleep_timer))
        }
        (Method::POST, ["sleep-timer"]) => handle_start_sleep_timer(&ctx.core, &body),
        (Method::DELETE, ["sleep-timer"]) => send_cmd(&ctx.core, Command::CancelSleepTimer),

        (Method::GET, ["queue"]) => handle_get_queue(ctx),
        (Method::POST, ["queue", "play"]) => handle_queue_play(&ctx.core, &body),
        (Method::POST, ["queue", "append"]) => handle_queue_song_ids(&ctx.core, &body, false),
        (Method::POST, ["queue", "play-next"]) => handle_queue_song_ids(&ctx.core, &body, true),
        (Method::POST, ["queue", "play-index"]) => handle_queue_play_index(&ctx.core, &body),
        (Method::POST, ["queue", idx, "play"]) => handle_queue_play_index_path(&ctx.core, idx),
        (Method::POST, ["queue", "move"]) => handle_queue_move(ctx, &body),
        (Method::DELETE, ["queue", idx]) => handle_queue_delete_index(ctx, idx),
        (Method::POST, ["queue", "remove"]) => handle_queue_remove(&ctx.core, &body),
        (Method::DELETE, ["queue"]) => send_cmd(&ctx.core, Command::QueueClear),
        (Method::GET, ["queue", "share"]) => handle_queue_share(ctx),
        (Method::POST, ["queue", "import"]) => handle_queue_import(&ctx.core, &body),

        (Method::GET, ["search"]) => handle_search(&ctx.core, &params).await,
        (Method::GET, ["library", "albums"]) => handle_albums(&ctx.core, &params).await,
        (Method::GET, ["library", "albums", id]) => {
            handle_album_detail(&ctx.core, &decode_segment(id)).await
        }
        (Method::GET, ["library", "artists"]) => handle_artists(&ctx.core, &params).await,
        (Method::GET, ["library", "artists", id]) => {
            handle_artist_detail(&ctx.core, &decode_segment(id)).await
        }
        (Method::GET, ["library", "songs"]) => handle_songs(&ctx.core, &params).await,
        (Method::GET, ["library", "songs", id]) => {
            handle_song_detail(&ctx.core, &decode_segment(id)).await
        }
        (Method::GET, ["library", "genres"]) => handle_genres(&ctx.core, &params).await,
        (Method::GET, ["library", "home"]) => handle_home(&ctx.core, &params).await,
        (Method::GET, ["library", "history"]) => handle_history(&ctx.core, &params).await,
        (Method::GET, ["library", "stats"]) => handle_stats(&ctx.core, &params).await,
        (Method::POST, ["library", "sync"]) => handle_library_sync(&ctx.core, &params, &body),
        (Method::GET, ["covers", id]) => {
            handle_cover(&ctx.core, &decode_segment(id), &params).await
        }
        (Method::GET, ["lyrics"]) => handle_lyrics(&ctx.core, &params).await,

        (Method::GET, ["playlists"]) => handle_playlists(&ctx.core, &params).await,
        (Method::GET, ["playlists", id]) => {
            handle_playlist_detail(&ctx.core, &decode_segment(id)).await
        }
        (Method::POST, ["playlists"]) => handle_create_playlist(&ctx.core, &body),
        (Method::PATCH, ["playlists", id]) => {
            handle_patch_playlist(&ctx.core, decode_segment(id), &body)
        }
        (Method::DELETE, ["playlists", id]) => send_cmd(
            &ctx.core,
            Command::PlaylistDelete {
                id: decode_segment(id),
            },
        ),
        (Method::POST, ["playlists", id, "songs"]) => {
            handle_playlist_add_songs(&ctx.core, decode_segment(id), &body)
        }
        (Method::DELETE, ["playlists", id, "songs"]) => {
            handle_playlist_remove_song(&ctx.core, decode_segment(id), &params, &body)
        }
        (Method::POST, ["playlists", id, "play"]) => {
            handle_playlist_play(&ctx.core, &decode_segment(id), &body).await
        }
        (Method::POST, ["playlists", id, "queue"]) => {
            handle_playlist_queue(&ctx.core, &decode_segment(id), &body).await
        }
        (Method::POST, ["star"]) => handle_star(&ctx.core, &body),
        (Method::POST, ["rate"]) => handle_rate(&ctx.core, &body),

        (Method::GET, ["equalizer"]) => handle_get_equalizer(ctx),
        (Method::PUT, ["equalizer"]) => handle_put_equalizer(ctx, &body),
        (Method::GET, ["replay-gain"]) => {
            let snap = read_snapshot(ctx);
            json_response(
                StatusCode::OK,
                &ReplayGainSettingsDto::from(&snap.replay_gain),
            )
        }
        (Method::PUT, ["replay-gain"]) => handle_put_replay_gain(ctx, &body),
        (Method::GET, ["radio"]) => handle_get_radio(&ctx.core).await,
        (Method::POST, ["radio", id, "play"]) => {
            handle_play_radio(&ctx.core, &decode_segment(id), &body).await
        }
        (Method::GET, ["offline"]) => handle_get_offline(ctx).await,
        (Method::PUT, ["offline", "mode"]) => handle_put_offline_mode(&ctx.core, &body),

        (Method::GET, ["audio", "devices"]) => handle_get_audio_devices(&ctx.core),
        (Method::PUT, ["audio", "device"]) => handle_put_audio_device(&ctx.core, &body),

        (Method::GET, ["profiles"]) => handle_get_profiles(&ctx.core).await,
        (Method::POST, ["profiles", "login"]) => handle_session_connect(&ctx.core, &body),

        (Method::GET, ["scrobble", "accounts"]) => handle_get_scrobble_accounts(ctx),
        (Method::POST, ["scrobble", "accounts"]) => {
            handle_add_scrobble_account(&ctx.core, &body).await
        }
        (Method::PATCH, ["scrobble", "accounts", id]) => {
            handle_patch_scrobble_account(&ctx.core, decode_segment(id), &body).await
        }
        (Method::DELETE, ["scrobble", "accounts", id]) => {
            handle_delete_scrobble_account(&ctx.core, decode_segment(id)).await
        }

        (Method::GET, ["session"]) => handle_get_session(ctx),
        (Method::POST, ["session", "connect"]) => handle_session_connect(&ctx.core, &body),
        (Method::POST, ["session", "confirm-plain-http"]) => {
            send_cmd(&ctx.core, Command::ConfirmPlainHttp)
        }
        (Method::POST, ["session", "cancel-plain-http"]) => {
            send_cmd(&ctx.core, Command::CancelPlainHttp)
        }
        (Method::POST, ["session", "disconnect"]) => send_cmd(&ctx.core, Command::SignInAgain),
        (Method::POST, ["session", "forget"]) => send_cmd(&ctx.core, Command::ForgetServer),

        _ => json_error(StatusCode::NOT_FOUND, "not found"),
    }
}

/// Infer a `Content-Type` header value from a static asset file extension.
pub fn content_type_for_path(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".htm") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".wasm") {
        "application/wasm"
    } else {
        "application/octet-stream"
    }
}

fn serve_webui_asset(assets: &WebUiAssets, method: &Method, path: &str) -> Response<Bytes> {
    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains("..") {
        return json_error(StatusCode::NOT_FOUND, "not found");
    }
    let Some((provided_ct, bytes)) = assets.get(rel) else {
        return json_error(StatusCode::NOT_FOUND, "not found");
    };
    let content_type = if provided_ct.is_empty() {
        content_type_for_path(rel)
    } else {
        provided_ct
    };
    let body = if *method == Method::HEAD {
        Bytes::new()
    } else {
        Bytes::from_static(bytes)
    };
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

#[derive(Serialize)]
struct AudioDeviceDto {
    name: String,
    description: String,
}

#[derive(Serialize)]
struct AudioOutputResponse {
    active_device: String,
    exclusive: bool,
    gapless: bool,
    devices: Vec<AudioDeviceDto>,
}

fn audio_output_response(core: &Core) -> Response<Bytes> {
    let settings = core.audio_output_settings();
    let devices = core
        .list_audio_devices()
        .into_iter()
        .map(|d| AudioDeviceDto {
            name: d.name,
            description: d.description,
        })
        .collect();
    json_response(
        StatusCode::OK,
        &AudioOutputResponse {
            active_device: settings.device,
            exclusive: settings.exclusive,
            gapless: settings.gapless,
            devices,
        },
    )
}

fn handle_get_audio_devices(core: &Core) -> Response<Bytes> {
    audio_output_response(core)
}

fn handle_put_audio_device(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        device: Option<String>,
        exclusive: Option<bool>,
        gapless: Option<bool>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    if req.device.is_none() && req.exclusive.is_none() && req.gapless.is_none() {
        return json_error(StatusCode::BAD_REQUEST, "no audio output fields provided");
    }
    if let Some(device) = req.device {
        core.set_audio_device(device);
    }
    if let Some(exclusive) = req.exclusive {
        core.set_audio_exclusive(exclusive);
    }
    if let Some(gapless) = req.gapless {
        core.set_gapless_audio(gapless);
    }
    audio_output_response(core)
}

#[derive(Serialize)]
struct ServerProfileDto {
    id: String,
    name: String,
    base_url: String,
    user_name: String,
    uses_plain_http: bool,
    plain_http_confirmed: bool,
}

async fn handle_get_profiles(core: &Core) -> Response<Bytes> {
    #[derive(Serialize)]
    struct ProfilesResponse {
        profiles: Vec<ServerProfileDto>,
    }
    let profiles = core
        .profiles()
        .await
        .into_iter()
        .map(|p| {
            let uses_plain_http = p.uses_plain_http();
            let plain_http_confirmed = !p.needs_plain_http_confirmation();
            ServerProfileDto {
                id: p.id,
                name: p.name,
                uses_plain_http,
                plain_http_confirmed,
                base_url: p.base_url,
                user_name: p.user_name,
            }
        })
        .collect();
    json_response(StatusCode::OK, &ProfilesResponse { profiles })
}

fn handle_get_session(ctx: &RouterContext) -> Response<Bytes> {
    let snap = read_snapshot(ctx);
    json_response(StatusCode::OK, &SessionStateDto::from(&snap.session))
}

fn handle_session_connect(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        #[serde(default)]
        name: String,
        url: String,
        user_name: String,
        password: String,
        #[serde(default)]
        confirm_plain_http: bool,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    if req.url.trim().is_empty() || req.user_name.trim().is_empty() || req.password.is_empty() {
        return json_error(
            StatusCode::BAD_REQUEST,
            "url, user_name, and password are required",
        );
    }
    let mut cmds = vec![Command::Connect {
        name: req.name,
        url: req.url,
        user_name: req.user_name,
        password: req.password,
    }];
    if req.confirm_plain_http {
        cmds.push(Command::ConfirmPlainHttp);
    }
    send_cmds(core, cmds)
}

fn handle_get_player(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct PlayerResponse {
        player: PlayerStateDto,
        stream_info: StreamInfoDto,
    }
    let snap = read_snapshot(ctx);
    json_response(
        StatusCode::OK,
        &PlayerResponse {
            player: PlayerStateDto::from(&snap.player),
            stream_info: StreamInfoDto::from(&snap.stream_info),
        },
    )
}

fn handle_seek(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        position_ms: i64,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(
            core,
            Command::Seek {
                position_ms: req.position_ms,
            },
        ),
        Err(resp) => resp,
    }
}

fn handle_volume(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        volume: i32,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(core, Command::SetVolume(req.volume)),
        Err(resp) => resp,
    }
}

fn handle_speed(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        speed: Option<f64>,
        pitch_correction: Option<bool>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let mut cmds = Vec::new();
    if let Some(speed) = req.speed {
        cmds.push(Command::SetSpeed(speed));
    }
    if let Some(pc) = req.pitch_correction {
        cmds.push(Command::SetPitchCorrection(pc));
    }
    if cmds.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "missing speed or pitch_correction");
    }
    send_cmds(core, cmds)
}

fn handle_modes(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        shuffle: Option<bool>,
        repeat: Option<String>,
        shuffle_style: Option<String>,
        auto_continue: Option<bool>,
        repeat_count: Option<i32>,
        stop_after_current: Option<bool>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let mut cmds = Vec::new();
    if let Some(v) = req.shuffle {
        cmds.push(Command::SetShuffle(v));
    }
    if let Some(ref s) = req.repeat {
        let Some(mode) = parse_repeat_mode(s) else {
            return json_error(StatusCode::BAD_REQUEST, "invalid repeat mode");
        };
        cmds.push(Command::SetRepeat(mode));
    }
    if let Some(ref s) = req.shuffle_style {
        let Some(style) = parse_shuffle_style(s) else {
            return json_error(StatusCode::BAD_REQUEST, "invalid shuffle_style");
        };
        cmds.push(Command::SetShuffleStyle(style));
    }
    if let Some(v) = req.auto_continue {
        cmds.push(Command::SetAutoContinue(v));
    }
    if let Some(v) = req.repeat_count {
        cmds.push(Command::SetRepeatCount(v));
    }
    if let Some(v) = req.stop_after_current {
        cmds.push(Command::SetStopAfterCurrent(v));
    }
    if cmds.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "no mode fields provided");
    }
    send_cmds(core, cmds)
}

fn handle_crossfade(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        seconds: i32,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(core, Command::SetCrossfadeSeconds(req.seconds)),
        Err(resp) => resp,
    }
}

fn handle_start_sleep_timer(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        minutes: Option<i32>,
        mode: Option<String>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    if let Some(minutes) = req.minutes {
        return send_cmd(core, Command::StartSleepTimer { minutes });
    }
    if let Some(ref mode_str) = req.mode {
        let Some(mode) = parse_sleep_timer_mode(mode_str) else {
            return json_error(StatusCode::BAD_REQUEST, "invalid sleep timer mode");
        };
        return send_cmd(core, Command::StartSleepTimerAtEnd(mode));
    }
    json_error(StatusCode::BAD_REQUEST, "minutes or mode is required")
}

fn handle_get_queue(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct QueueResponse {
        entries: Vec<QueueEntryDto>,
        queue_order: Vec<u64>,
        play_order: Vec<PlayOrderEntryDto>,
        current_entry_id: u64,
        queue_index: Option<usize>,
    }
    let snap = read_snapshot(ctx);
    json_response(
        StatusCode::OK,
        &QueueResponse {
            entries: snap.queue.iter().map(QueueEntryDto::from).collect(),
            queue_order: snap.queue_order,
            play_order: snap
                .play_order
                .iter()
                .map(PlayOrderEntryDto::from)
                .collect(),
            current_entry_id: snap.player.current_entry_id,
            queue_index: snap.player.queue_index,
        },
    )
}

fn handle_queue_play(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        song_ids: Vec<String>,
        #[serde(default)]
        start: usize,
        #[serde(default)]
        shuffled: bool,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let cmd = if req.shuffled {
        Command::PlayShuffled {
            song_ids: req.song_ids,
        }
    } else {
        Command::Play {
            song_ids: req.song_ids,
            start: req.start,
        }
    };
    send_cmd(core, cmd)
}

fn handle_queue_song_ids(core: &Core, body: &[u8], play_next: bool) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        song_ids: Vec<String>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let cmd = if play_next {
        Command::QueuePlayNext {
            song_ids: req.song_ids,
        }
    } else {
        Command::QueueAppend {
            song_ids: req.song_ids,
        }
    };
    send_cmd(core, cmd)
}

fn handle_queue_play_index(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        index: usize,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(core, Command::PlayIndex(req.index)),
        Err(resp) => resp,
    }
}

fn handle_queue_play_index_path(core: &Core, idx_str: &str) -> Response<Bytes> {
    let Ok(index) = idx_str.parse::<usize>() else {
        return json_error(StatusCode::BAD_REQUEST, "invalid queue index");
    };
    send_cmd(core, Command::PlayIndex(index))
}

fn handle_queue_move(ctx: &RouterContext, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        entry_id: Option<u64>,
        from: Option<usize>,
        to: usize,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let entry_id = if let Some(id) = req.entry_id {
        id
    } else if let Some(from) = req.from {
        let snap = read_snapshot(ctx);
        let Some(entry) = snap.queue.get(from) else {
            return json_error(StatusCode::NOT_FOUND, "queue index out of bounds");
        };
        entry.id
    } else {
        return json_error(StatusCode::BAD_REQUEST, "entry_id or from is required");
    };
    send_cmd(
        &ctx.core,
        Command::QueueMove {
            entry_id,
            to: req.to,
        },
    )
}

fn handle_queue_delete_index(ctx: &RouterContext, idx_str: &str) -> Response<Bytes> {
    let Ok(index) = idx_str.parse::<usize>() else {
        return json_error(StatusCode::BAD_REQUEST, "invalid queue index");
    };
    let snap = read_snapshot(ctx);
    let Some(entry) = snap.queue.get(index) else {
        return json_error(StatusCode::NOT_FOUND, "queue index out of bounds");
    };
    send_cmd(
        &ctx.core,
        Command::QueueRemove {
            entry_ids: vec![entry.id],
        },
    )
}

fn handle_queue_remove(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        entry_ids: Vec<u64>,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(
            core,
            Command::QueueRemove {
                entry_ids: req.entry_ids,
            },
        ),
        Err(resp) => resp,
    }
}

fn handle_queue_share(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct ShareResponse {
        code: String,
        song_ids: Vec<String>,
    }
    let snap = read_snapshot(ctx);
    let ids: Vec<String> = snap.queue.iter().map(|e| e.song.id.clone()).collect();
    match QueueCode::encode(&ids) {
        Ok(code) => json_response(
            StatusCode::OK,
            &ShareResponse {
                code,
                song_ids: ids,
            },
        ),
        Err(err) => json_error(
            StatusCode::BAD_REQUEST,
            format!("failed to encode queue: {err:?}"),
        ),
    }
}

fn handle_queue_import(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        code: String,
        mode: Option<String>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let decoded = match QueueCode::decode(&req.code) {
        Ok(d) => d,
        Err(err) => {
            return json_error(
                StatusCode::BAD_REQUEST,
                format!("invalid queue code: {err:?}"),
            );
        }
    };
    let cmd = match req.mode.as_deref() {
        Some("append") => Command::QueueAppend {
            song_ids: decoded.ids,
        },
        Some("play_next") => Command::QueuePlayNext {
            song_ids: decoded.ids,
        },
        _ => Command::Play {
            song_ids: decoded.ids,
            start: 0,
        },
    };
    send_cmd(core, cmd)
}

async fn handle_search(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let text = params
        .get("q")
        .or_else(|| params.get("query"))
        .cloned()
        .unwrap_or_default();
    let limit = query_i32(params, "limit", 20).clamp(1, 200);
    let offset = query_i32(params, "offset", 0).max(0);
    let sort = SortSpec::new(
        params.get("sort").cloned().unwrap_or_default(),
        query_bool(params, "desc", false),
    );
    match core.search_page(text, sort, limit, offset).await {
        Ok(results) => json_response(StatusCode::OK, &SearchResultsDto::from(&results)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_albums(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let query = build_library_query(LibraryEntity::Album, params);
    let page = build_page_request(params);
    match core.albums(query, page).await {
        Ok(p) => json_response(StatusCode::OK, &PageDto::<AlbumDto>::from_page(&p)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_album_detail(core: &Core, id: &str) -> Response<Bytes> {
    #[derive(Serialize)]
    struct AlbumDetailResponse {
        album: AlbumDto,
        songs: Vec<SongDto>,
    }
    match core.album_detail(id.to_owned()).await {
        Ok((album, songs)) => json_response(
            StatusCode::OK,
            &AlbumDetailResponse {
                album: AlbumDto::from(&album),
                songs: songs.iter().map(SongDto::from).collect(),
            },
        ),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_artists(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let query = build_library_query(LibraryEntity::Artist, params);
    let page = build_page_request(params);
    match core.artists(query, page).await {
        Ok(p) => json_response(StatusCode::OK, &PageDto::<ArtistDto>::from_page(&p)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_artist_detail(core: &Core, id: &str) -> Response<Bytes> {
    #[derive(Serialize)]
    struct ArtistDetailResponse {
        artist: Option<ArtistDto>,
        info: ArtistInfoViewDto,
        albums: Vec<AlbumDto>,
    }
    let (artist, albums) = match core.artist_detail(id.to_owned()).await {
        Ok(detail) => detail,
        Err(err) => return core_error_response(&err),
    };
    let info = match core.refresh_artist_info(id.to_owned()).await {
        Ok(Some(info)) => info,
        _ => match core.artist_info(id.to_owned()).await {
            Ok(info) => info,
            Err(err) => return core_error_response(&err),
        },
    };
    json_response(
        StatusCode::OK,
        &ArtistDetailResponse {
            artist: Some(ArtistDto::from(&artist)),
            info: ArtistInfoViewDto::from(&info),
            albums: albums.iter().map(AlbumDto::from).collect(),
        },
    )
}

async fn handle_songs(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let query = build_library_query(LibraryEntity::Song, params);
    let page = build_page_request(params);
    match core.songs(query, page).await {
        Ok(p) => json_response(StatusCode::OK, &PageDto::<SongDto>::from_page(&p)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_song_detail(core: &Core, id: &str) -> Response<Bytes> {
    match core.song_details(vec![id.to_owned()]).await {
        Ok(details) => {
            if let Some(song) = details.found.first() {
                json_response(StatusCode::OK, &SongDto::from(song))
            } else {
                json_error(StatusCode::NOT_FOUND, "song not found")
            }
        }
        Err(err) => core_error_response(&err),
    }
}

async fn handle_genres(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let query = build_library_query(LibraryEntity::Genre, params);
    let page = build_page_request(params);
    match core.genres(query, page).await {
        Ok(p) => json_response(StatusCode::OK, &PageDto::<GenreDto>::from_page(&p)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_home(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let kind = params
        .get("kind")
        .cloned()
        .unwrap_or_else(|| "recent".to_owned());
    let force = query_bool(params, "force", false);
    let offset = query_i32(params, "offset", 0).max(0);
    let limit = query_i32(params, "limit", HOME_LIST_SIZE).clamp(1, 500);
    if offset > 0 || limit != HOME_LIST_SIZE {
        return match core.home_albums_page(kind, limit, offset).await {
            Ok(home) => json_response(StatusCode::OK, &HomeAlbumsDto::from(&home)),
            Err(err) => core_error_response(&err),
        };
    }
    match core.refresh_home_albums(kind.clone(), force).await {
        Ok(Some(home)) => return json_response(StatusCode::OK, &HomeAlbumsDto::from(&home)),
        Ok(None) => {}
        Err(refresh_err) => {
            if let Ok(cached) = core.home_albums(kind).await {
                if !cached.albums.is_empty() {
                    return json_response(StatusCode::OK, &HomeAlbumsDto::from(&cached));
                }
            }
            return core_error_response(&refresh_err);
        }
    }
    match core.home_albums(kind).await {
        Ok(home) => json_response(StatusCode::OK, &HomeAlbumsDto::from(&home)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_history(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let sort = SortSpec::new(
        params.get("sort").cloned().unwrap_or_default(),
        query_bool(params, "desc", true),
    );
    match core.play_history(sort).await {
        Ok(entries) => {
            let dtos: Vec<PlayHistoryEntryDto> =
                entries.iter().map(PlayHistoryEntryDto::from).collect();
            json_response(StatusCode::OK, &dtos)
        }
        Err(err) => core_error_response(&err),
    }
}

fn handle_library_sync(
    core: &Core,
    params: &HashMap<String, String>,
    body: &[u8],
) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        force: Option<bool>,
    }
    let body_force = if body.is_empty() {
        None
    } else {
        match parse_json::<Req>(body) {
            Ok(req) => req.force,
            Err(resp) => return resp,
        }
    };
    let force = body_force.unwrap_or_else(|| query_bool(params, "force", true));
    send_cmd(core, Command::Refresh { force })
}

async fn handle_stats(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let since_ms = query_i64(params, "since_ms", 0);
    let until_ms = query_i64(params, "until_ms", 0);
    let limit = query_i32(params, "limit", 10).clamp(1, 100);
    match core.listening_stats(since_ms, until_ms, limit).await {
        Ok(report) => json_response(StatusCode::OK, &ListeningStatsReportDto::from(&report)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_cover(core: &Core, id: &str, params: &HashMap<String, String>) -> Response<Bytes> {
    let size = query_i32(params, "size", 0).max(0);
    let use_offline = query_bool(params, "offline", true);
    match core.cover_art(id.to_owned(), size, use_offline).await {
        Ok(data) => {
            let content_type = detect_image_content_type(&data);
            let mut resp = Response::new(Bytes::from(data));
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
            resp
        }
        Err(err) => core_error_response(&err),
    }
}

async fn handle_lyrics(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let request = LyricsRequest {
        song_id: params.get("song_id").cloned().unwrap_or_default(),
        artist: params.get("artist").cloned().unwrap_or_default(),
        title: params.get("title").cloned().unwrap_or_default(),
        album: params.get("album").cloned().unwrap_or_default(),
        duration_ms: query_i64(params, "duration_ms", 0),
    };
    match core.lyrics(request).await {
        Ok(result) => json_response(StatusCode::OK, &LyricsResultDto::from(&result)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_playlists(core: &Core, params: &HashMap<String, String>) -> Response<Bytes> {
    let query = build_library_query(LibraryEntity::Playlist, params);
    let page = build_page_request(params);
    match core.playlists(query, page).await {
        Ok(p) => json_response(StatusCode::OK, &PageDto::<PlaylistDto>::from_page(&p)),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_playlist_detail(core: &Core, id: &str) -> Response<Bytes> {
    #[derive(Serialize)]
    struct PlaylistDetailResponse {
        playlist: PlaylistDto,
        songs: Vec<SongDto>,
    }
    match core.playlist_detail(id.to_owned()).await {
        Ok((playlist, songs)) => json_response(
            StatusCode::OK,
            &PlaylistDetailResponse {
                playlist: PlaylistDto::from(&playlist),
                songs: songs.iter().map(SongDto::from).collect(),
            },
        ),
        Err(err) => core_error_response(&err),
    }
}

fn handle_create_playlist(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        name: String,
        #[serde(default)]
        public: bool,
        #[serde(default)]
        song_ids: Vec<String>,
        #[serde(default)]
        from_queue: bool,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let cmd = if req.from_queue {
        Command::PlaylistCreateFromQueue {
            name: req.name,
            public: req.public,
        }
    } else {
        Command::PlaylistCreate {
            name: req.name,
            public: req.public,
            song_ids: req.song_ids,
        }
    };
    send_cmd(core, cmd)
}

fn handle_patch_playlist(core: &Core, id: String, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        name: Option<String>,
        public: Option<bool>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let mut cmds = Vec::new();
    if let Some(name) = req.name {
        cmds.push(Command::PlaylistRename {
            id: id.clone(),
            name,
        });
    }
    if let Some(public) = req.public {
        cmds.push(Command::PlaylistSetPublic { id, public });
    }
    if cmds.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "name or public is required");
    }
    send_cmds(core, cmds)
}

fn handle_playlist_add_songs(core: &Core, id: String, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        song_ids: Vec<String>,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(
            core,
            Command::PlaylistAddSongs {
                id,
                song_ids: req.song_ids,
            },
        ),
        Err(resp) => resp,
    }
}

fn handle_playlist_remove_song(
    core: &Core,
    id: String,
    params: &HashMap<String, String>,
    body: &[u8],
) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        row: usize,
    }
    let row = if let Some(row_str) = params.get("row") {
        let Ok(r) = row_str.parse::<usize>() else {
            return json_error(StatusCode::BAD_REQUEST, "invalid row");
        };
        r
    } else {
        match parse_json::<Req>(body) {
            Ok(req) => req.row,
            Err(resp) => return resp,
        }
    };
    send_cmd(core, Command::PlaylistRemoveAt { id, row })
}

#[allow(clippy::result_large_err)]
async fn fetch_playlist_song_ids(core: &Core, id: &str) -> Result<Vec<String>, Response<Bytes>> {
    match core.playlist_detail(id.to_owned()).await {
        Ok((_, songs)) => Ok(songs.into_iter().map(|s| s.id).collect()),
        Err(err) => Err(core_error_response(&err)),
    }
}

async fn handle_playlist_play(core: &Core, id: &str, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize, Default)]
    struct Req {
        #[serde(default)]
        start: usize,
        #[serde(default)]
        shuffled: bool,
    }
    let req: Req = if body.is_empty() {
        Req::default()
    } else {
        match parse_json(body) {
            Ok(r) => r,
            Err(resp) => return resp,
        }
    };
    let song_ids = match fetch_playlist_song_ids(core, id).await {
        Ok(ids) => ids,
        Err(resp) => return resp,
    };
    let cmd = if req.shuffled {
        Command::PlayShuffled { song_ids }
    } else {
        Command::Play {
            song_ids,
            start: req.start,
        }
    };
    send_cmd(core, cmd)
}

async fn handle_playlist_queue(core: &Core, id: &str, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize, Default)]
    struct Req {
        #[serde(default)]
        next: bool,
    }
    let req: Req = if body.is_empty() {
        Req::default()
    } else {
        match parse_json(body) {
            Ok(r) => r,
            Err(resp) => return resp,
        }
    };
    let song_ids = match fetch_playlist_song_ids(core, id).await {
        Ok(ids) => ids,
        Err(resp) => return resp,
    };
    let cmd = if req.next {
        Command::QueuePlayNext { song_ids }
    } else {
        Command::QueueAppend { song_ids }
    };
    send_cmd(core, cmd)
}

fn handle_star(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        kind: String,
        id: String,
        #[serde(default = "default_true")]
        starred: bool,
    }
    fn default_true() -> bool {
        true
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let Some(kind) = parse_item_kind(&req.kind) else {
        return json_error(StatusCode::BAD_REQUEST, "invalid kind");
    };
    let cmd = if req.starred {
        Command::Star { kind, id: req.id }
    } else {
        Command::Unstar { kind, id: req.id }
    };
    send_cmd(core, cmd)
}

fn handle_rate(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        song_id: String,
        rating: i32,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(
            core,
            Command::SetRating {
                song_id: req.song_id,
                rating: req.rating,
            },
        ),
        Err(resp) => resp,
    }
}

fn handle_get_equalizer(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct EqResponse {
        state: EqualizerStateDto,
        presets: Vec<EqualizerPresetDto>,
    }
    let snap = read_snapshot(ctx);
    let presets = built_in_equalizer_presets()
        .iter()
        .map(EqualizerPresetDto::from)
        .collect();
    json_response(
        StatusCode::OK,
        &EqResponse {
            state: EqualizerStateDto::from(&snap.equalizer),
            presets,
        },
    )
}

fn handle_put_equalizer(ctx: &RouterContext, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        enabled: Option<bool>,
        auto_headroom: Option<bool>,
        preamp_db: Option<f64>,
        gains_db: Option<[f64; EqSettings::BANDS]>,
        preset_id: Option<String>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let mut cmds = Vec::new();
    if let Some(preset_id) = req.preset_id {
        cmds.push(Command::ApplyEqualizerPreset { id: preset_id });
    }
    if req.enabled.is_some()
        || req.auto_headroom.is_some()
        || req.preamp_db.is_some()
        || req.gains_db.is_some()
    {
        let mut settings = read_snapshot(ctx).equalizer.settings;
        if let Some(v) = req.enabled {
            settings.enabled = v;
        }
        if let Some(v) = req.auto_headroom {
            settings.auto_headroom = v;
        }
        if let Some(v) = req.preamp_db {
            settings.preamp_db = v;
        }
        if let Some(v) = req.gains_db {
            settings.gains_db = v;
        }
        cmds.push(Command::SetEqualizer(settings));
    }
    if cmds.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "no equalizer fields provided");
    }
    send_cmds(&ctx.core, cmds)
}

fn handle_put_replay_gain(ctx: &RouterContext, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        mode: Option<String>,
        preamp_db: Option<f64>,
        fallback_db: Option<f64>,
        prevent_clipping: Option<bool>,
    }
    let req = match parse_json::<Req>(body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let mut settings = read_snapshot(ctx).replay_gain;
    if let Some(ref mode_str) = req.mode {
        let Some(mode) = parse_replay_gain_mode(mode_str) else {
            return json_error(StatusCode::BAD_REQUEST, "invalid replay gain mode");
        };
        settings.mode = mode;
    }
    if let Some(v) = req.preamp_db {
        settings.preamp_db = v;
    }
    if let Some(v) = req.fallback_db {
        settings.fallback_db = v;
    }
    if let Some(v) = req.prevent_clipping {
        settings.prevent_clipping = v;
    }
    send_cmd(&ctx.core, Command::SetReplayGain(settings))
}

async fn handle_get_radio(core: &Core) -> Response<Bytes> {
    match core.radio_stations().await {
        Ok(stations) => {
            let dtos: Vec<InternetRadioStationDto> =
                stations.iter().map(InternetRadioStationDto::from).collect();
            json_response(StatusCode::OK, &dtos)
        }
        Err(err) => core_error_response(&err),
    }
}

async fn handle_play_radio(core: &Core, id: &str, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize, Default)]
    struct Req {
        name: Option<String>,
        stream_url: Option<String>,
        cover_art_id: Option<String>,
    }
    let req: Req = if body.is_empty() {
        Req::default()
    } else {
        match parse_json(body) {
            Ok(r) => r,
            Err(resp) => return resp,
        }
    };
    if let Some(stream_url) = req.stream_url {
        return send_cmd(
            core,
            Command::PlayRadio {
                station_id: id.to_owned(),
                name: req.name.unwrap_or_default(),
                stream_url,
                cover_art_id: req.cover_art_id.unwrap_or_default(),
            },
        );
    }
    match core.radio_stations().await {
        Ok(stations) => {
            let Some(station) = stations.into_iter().find(|s| s.id == id) else {
                return json_error(StatusCode::NOT_FOUND, "radio station not found");
            };
            send_cmd(
                core,
                Command::PlayRadio {
                    station_id: station.id,
                    name: station.name,
                    stream_url: station.stream_url,
                    cover_art_id: station.cover_art_id,
                },
            )
        }
        Err(err) => core_error_response(&err),
    }
}

async fn handle_get_offline(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct OfflineResponse {
        state: OfflineStateDto,
        downloads: crate::dto::DownloadsStateDto,
        snapshot: OfflineSnapshotDto,
    }
    let snap = read_snapshot(ctx);
    let offline_snap = ctx.core.offline_snapshot().await;
    json_response(
        StatusCode::OK,
        &OfflineResponse {
            state: OfflineStateDto::from(&snap.offline),
            downloads: crate::dto::DownloadsStateDto::from(&snap.downloads),
            snapshot: OfflineSnapshotDto::from(&offline_snap),
        },
    )
}

fn handle_put_offline_mode(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        offline: bool,
    }
    match parse_json::<Req>(body) {
        Ok(req) => send_cmd(core, Command::SetOfflineMode(req.offline)),
        Err(resp) => resp,
    }
}

fn handle_get_scrobble_accounts(ctx: &RouterContext) -> Response<Bytes> {
    #[derive(Serialize)]
    struct AccountsResponse {
        accounts: Vec<ScrobbleAccountDto>,
    }
    let snap = read_snapshot(ctx);
    let accounts = snap
        .scrobble
        .accounts
        .iter()
        .map(ScrobbleAccountDto::from)
        .collect();
    json_response(StatusCode::OK, &AccountsResponse { accounts })
}

async fn handle_add_scrobble_account(core: &Core, body: &[u8]) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        user_name: String,
        password: String,
    }
    #[derive(Serialize)]
    struct AddAccountResponse {
        account: ScrobbleAccountDto,
    }
    let req = match parse_json::<Req>(body) {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match core.add_scrobble_account(req.user_name, req.password).await {
        Ok(account) => json_response(
            StatusCode::CREATED,
            &AddAccountResponse {
                account: ScrobbleAccountDto::from(&account),
            },
        ),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_patch_scrobble_account(
    core: &Core,
    id: String,
    body: &[u8],
) -> Response<Bytes> {
    #[derive(Deserialize)]
    struct Req {
        enabled: bool,
    }
    #[derive(Serialize)]
    struct SimpleOkResponse {
        ok: bool,
    }
    let req = match parse_json::<Req>(body) {
        Ok(req) => req,
        Err(resp) => return resp,
    };
    match core.set_scrobble_account_enabled(id, req.enabled).await {
        Ok(()) => json_response(StatusCode::OK, &SimpleOkResponse { ok: true }),
        Err(err) => core_error_response(&err),
    }
}

async fn handle_delete_scrobble_account(core: &Core, id: String) -> Response<Bytes> {
    #[derive(Serialize)]
    struct SimpleOkResponse {
        ok: bool,
    }
    match core.remove_scrobble_account(id).await {
        Ok(()) => json_response(StatusCode::OK, &SimpleOkResponse { ok: true }),
        Err(err) => core_error_response(&err),
    }
}
