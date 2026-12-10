// ES Module HTTP + WebSocket client for flutterplay /api/v1

const STORAGE_URL_KEY = "flutterplay_remote_url";
const STORAGE_TOKEN_KEY = "flutterplay_remote_token";
const STORAGE_THEME_KEY = "flutterplay_remote_theme";

export function defaultServerUrl() {
  if (window.location.protocol === "http:" || window.location.protocol === "https:") {
    return window.location.origin;
  }
  return "http://127.0.0.1:8765";
}

export function loadConfig() {
  const params = new URLSearchParams(window.location.search);
  const urlToken = params.get("token");
  if (urlToken !== null) {
    localStorage.setItem(STORAGE_TOKEN_KEY, urlToken);
  }
  const storedUrl = localStorage.getItem(STORAGE_URL_KEY);
  const serverUrl = (storedUrl || defaultServerUrl()).replace(/\/+$/, "");
  const token = localStorage.getItem(STORAGE_TOKEN_KEY) || "";
  return { serverUrl, token, hasCustomUrl: Boolean(storedUrl) };
}

export function saveConfig({ serverUrl, token }) {
  const cleanUrl = (serverUrl || "").trim().replace(/\/+$/, "");
  if (cleanUrl && cleanUrl !== defaultServerUrl()) {
    localStorage.setItem(STORAGE_URL_KEY, cleanUrl);
  } else {
    localStorage.removeItem(STORAGE_URL_KEY);
  }
  if (token) {
    localStorage.setItem(STORAGE_TOKEN_KEY, token);
  } else {
    localStorage.removeItem(STORAGE_TOKEN_KEY);
  }
}

export function resetServerUrl() {
  localStorage.removeItem(STORAGE_URL_KEY);
}

export function loadTheme() {
  return localStorage.getItem(STORAGE_THEME_KEY) === "light" ? "light" : "dark";
}

export function saveTheme(theme) {
  localStorage.setItem(STORAGE_THEME_KEY, theme === "light" ? "light" : "dark");
}

export class ApiError extends Error {
  constructor(status, message) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }
}

export class ApiClient {
  constructor(config) {
    this.serverUrl = config.serverUrl;
    this.token = config.token;
  }

  setConfig(config) {
    this.serverUrl = config.serverUrl;
    this.token = config.token;
  }

  coverUrl(coverArtId, size = 512) {
    if (!coverArtId) return "";
    const base = `${this.serverUrl}/api/v1/covers/${encodeURIComponent(coverArtId)}?size=${size}`;
    return this.token ? `${base}&token=${encodeURIComponent(this.token)}` : base;
  }

  async request(path, options = {}) {
    const url = `${this.serverUrl}${path}`;
    const headers = new Headers(options.headers || {});
    if (this.token && options.auth !== false) {
      headers.set("Authorization", `Bearer ${this.token}`);
    }
    let body = options.body;
    if (body !== undefined && typeof body !== "string") {
      headers.set("Content-Type", "application/json");
      body = JSON.stringify(body);
    }
    const resp = await fetch(url, {
      method: options.method || "GET",
      headers,
      body,
    });
    const text = await resp.text();
    let data = null;
    if (text) {
      try {
        data = JSON.parse(text);
      } catch {
        data = null;
      }
    }
    if (!resp.ok) {
      const msg = (data && data.error) || resp.statusText || `HTTP ${resp.status}`;
      throw new ApiError(resp.status, msg);
    }
    return data;
  }

  // Health & Snapshot
  health() {
    return this.request("/api/v1/health", { auth: false });
  }

  status() {
    return this.request("/api/v1/status");
  }

  // Player
  play() {
    return this.request("/api/v1/player/play", { method: "POST" });
  }

  pause() {
    return this.request("/api/v1/player/pause", { method: "POST" });
  }

  toggle() {
    return this.request("/api/v1/player/toggle", { method: "POST" });
  }

  stop() {
    return this.request("/api/v1/player/stop", { method: "POST" });
  }

  next() {
    return this.request("/api/v1/player/next", { method: "POST" });
  }

  previous() {
    return this.request("/api/v1/player/previous", { method: "POST" });
  }

  seek(positionMs) {
    return this.request("/api/v1/player/seek", {
      method: "POST",
      body: { position_ms: Math.round(positionMs) },
    });
  }

  setVolume(volume) {
    return this.request("/api/v1/player/volume", {
      method: "PUT",
      body: { volume: Math.round(volume) },
    });
  }

  setModes(modes) {
    return this.request("/api/v1/player/modes", {
      method: "PUT",
      body: modes,
    });
  }

  // Queue
  queuePlay(songIds, start = 0, shuffled = false) {
    return this.request("/api/v1/queue/play", {
      method: "POST",
      body: { song_ids: songIds, start, shuffled },
    });
  }

  queueAppend(songIds) {
    return this.request("/api/v1/queue/append", {
      method: "POST",
      body: { song_ids: songIds },
    });
  }

  queuePlayNext(songIds) {
    return this.request("/api/v1/queue/play-next", {
      method: "POST",
      body: { song_ids: songIds },
    });
  }

  queuePlayIndex(index) {
    return this.request("/api/v1/queue/play-index", {
      method: "POST",
      body: { index },
    });
  }

  queueMove(entryId, to) {
    return this.request("/api/v1/queue/move", {
      method: "POST",
      body: { entry_id: entryId, to },
    });
  }

  queueRemove(entryIds) {
    return this.request("/api/v1/queue/remove", {
      method: "POST",
      body: { entry_ids: entryIds },
    });
  }

  queueClear() {
    return this.request("/api/v1/queue", { method: "DELETE" });
  }

  // Library & Search
  search(q, limit = 30, offset = 0) {
    const params = new URLSearchParams({ q, limit: String(limit) });
    if (offset > 0) params.set("offset", String(offset));
    return this.request(`/api/v1/search?${params.toString()}`);
  }

  home(kind = "recent", force = false, offset = 0, limit = 20) {
    const params = new URLSearchParams({ kind });
    if (force) params.set("force", "1");
    if (offset > 0) params.set("offset", String(offset));
    if (limit !== 20) params.set("limit", String(limit));
    return this.request(`/api/v1/library/home?${params.toString()}`);
  }

  syncLibrary(force = true) {
    return this.request("/api/v1/library/sync", {
      method: "POST",
      body: { force },
    });
  }

  albums(offset = 0, limit = 60) {
    const params = new URLSearchParams({ offset: String(offset), limit: String(limit) });
    return this.request(`/api/v1/library/albums?${params.toString()}`);
  }

  albumDetail(id) {
    return this.request(`/api/v1/library/albums/${encodeURIComponent(id)}`);
  }

  artists(offset = 0, limit = 100) {
    const params = new URLSearchParams({ offset: String(offset), limit: String(limit) });
    return this.request(`/api/v1/library/artists?${params.toString()}`);
  }

  artistDetail(id) {
    return this.request(`/api/v1/library/artists/${encodeURIComponent(id)}`);
  }

  playlists(offset = 0, limit = 100) {
    const params = new URLSearchParams({ offset: String(offset), limit: String(limit) });
    return this.request(`/api/v1/playlists?${params.toString()}`);
  }

  playlistDetail(id) {
    return this.request(`/api/v1/playlists/${encodeURIComponent(id)}`);
  }

  playlistPlay(id, start = 0, shuffled = false) {
    return this.request(`/api/v1/playlists/${encodeURIComponent(id)}/play`, {
      method: "POST",
      body: { start, shuffled },
    });
  }

  playlistQueue(id, next = false) {
    return this.request(`/api/v1/playlists/${encodeURIComponent(id)}/queue`, {
      method: "POST",
      body: { next },
    });
  }

  radio() {
    return this.request("/api/v1/radio");
  }

  radioPlay(id) {
    return this.request(`/api/v1/radio/${encodeURIComponent(id)}/play`, {
      method: "POST",
      body: {},
    });
  }

  star(kind, id, starred = true) {
    return this.request("/api/v1/star", {
      method: "POST",
      body: { kind, id, starred },
    });
  }

  lyrics({ songId, artist, title, album, durationMs } = {}) {
    const params = new URLSearchParams();
    if (songId) params.set("song_id", String(songId));
    if (artist) params.set("artist", artist);
    if (title) params.set("title", title);
    if (album) params.set("album", album);
    if (durationMs !== undefined && durationMs !== null && Number(durationMs) > 0) {
      params.set("duration_ms", String(Math.round(Number(durationMs))));
    }
    const qs = params.toString();
    return this.request(qs ? `/api/v1/lyrics?${qs}` : "/api/v1/lyrics");
  }

  // Audio / DSP
  getAudioDevices() {
    return this.request("/api/v1/audio/devices");
  }

  putAudioDevice(payload) {
    return this.request("/api/v1/audio/device", {
      method: "PUT",
      body: payload,
    });
  }

  getEqualizer() {
    return this.request("/api/v1/equalizer");
  }

  putEqualizer(payload) {
    return this.request("/api/v1/equalizer", {
      method: "PUT",
      body: payload,
    });
  }

  putReplayGain(payload) {
    return this.request("/api/v1/replay-gain", {
      method: "PUT",
      body: payload,
    });
  }

  // System, Profiles, Session & Sleep Timer
  getProfiles() {
    return this.request("/api/v1/profiles");
  }

  loginProfile(payload) {
    return this.request("/api/v1/profiles/login", {
      method: "POST",
      body: payload,
    });
  }

  confirmPlainHttp() {
    return this.request("/api/v1/session/confirm-plain-http", { method: "POST" });
  }

  cancelPlainHttp() {
    return this.request("/api/v1/session/cancel-plain-http", { method: "POST" });
  }

  disconnectSession() {
    return this.request("/api/v1/session/disconnect", { method: "POST" });
  }

  forgetSession() {
    return this.request("/api/v1/session/forget", { method: "POST" });
  }

  startSleepTimer(payload) {
    return this.request("/api/v1/sleep-timer", {
      method: "POST",
      body: payload,
    });
  }

  cancelSleepTimer() {
    return this.request("/api/v1/sleep-timer", { method: "DELETE" });
  }

  // Scrobble Accounts
  getScrobbleAccounts() {
    return this.request("/api/v1/scrobble/accounts");
  }

  addScrobbleAccount(payload) {
    return this.request("/api/v1/scrobble/accounts", {
      method: "POST",
      body: payload,
    });
  }

  setScrobbleAccountEnabled(id, enabled) {
    return this.request(`/api/v1/scrobble/accounts/${encodeURIComponent(id)}`, {
      method: "PATCH",
      body: { enabled },
    });
  }

  removeScrobbleAccount(id) {
    return this.request(`/api/v1/scrobble/accounts/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
  }

  // WebSocket
  openWebSocket({ onOpen, onEvent, onClose, onError }) {
    const httpUrl = new URL(this.serverUrl);
    const wsProto = httpUrl.protocol === "https:" ? "wss:" : "ws:";
    const wsUrl = new URL(`${wsProto}//${httpUrl.host}/api/v1/ws`);
    if (this.token) {
      wsUrl.searchParams.set("token", this.token);
    }
    const ws = new WebSocket(wsUrl.toString());
    ws.addEventListener("open", () => onOpen && onOpen());
    ws.addEventListener("message", (evt) => {
      try {
        const msg = JSON.parse(evt.data);
        if (onEvent) onEvent(msg);
      } catch {
        // Ignore malformed WS payloads
      }
    });
    ws.addEventListener("close", (evt) => onClose && onClose(evt));
    ws.addEventListener("error", (evt) => onError && onError(evt));
    return ws;
  }
}
