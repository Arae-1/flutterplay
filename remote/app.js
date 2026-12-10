import {
  ApiClient,
  ApiError,
  defaultServerUrl,
  loadConfig,
  loadTheme,
  resetServerUrl,
  saveConfig,
  saveTheme,
} from "/api.js";

const EQ_BAND_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

const state = {
  config: loadConfig(),
  theme: loadTheme(),
  ws: null,
  wsTimer: null,
  wsBackoffMs: 1000,
  httpConnected: false,
  pollTimer: null,
  connStatus: "offline",
  activeTab: "queue",
  libSubtab: "home",
  homeKind: "recent",
  searchQuery: "",
  libView: "list",
  libCurrentView: { type: "list" },
  libStack: [],
  libPage: {
    mode: "home",
    offset: 0,
    totalCount: null,
    items: [],
    searchArtists: [],
    searchAlbums: [],
    searchSongs: [],
    loading: false,
    hasMore: false,
  },
  isSeeking: false,
  lastVolume: 80,
  lastSyncAtMs: Date.now(),
  lastQueueKey: null,
  lastQueueCurrentKey: null,
  lastAudioDeviceKey: null,
  lyrics: {
    songId: null,
    status: "idle",
    lyrics: null,
    loading: false,
    error: null,
    activeLineIndex: -1,
    requestSeq: 0,
    autoScrollPaused: false,
  },
  audioOutput: { active_device: "", exclusive: false, gapless: false, devices: [] },
  eqPresets: [],
  profiles: [],
  snapshot: {
    session: {
      phase: "no_server",
      server_url: "",
      profile_name: "",
      user_name: "",
      server_name: "",
      uses_plain_http: false,
      awaiting_plain_http: false,
      sync_phase: "idle",
      sync_done: 0,
      sync_total: 0,
      syncing: false,
      error: null,
    },
    player: {
      playing: false,
      loading: false,
      song: null,
      current_entry_id: 0,
      queue_index: null,
      position_ms: 0,
      duration_ms: 0,
      volume: 100,
      muted: false,
      shuffle: false,
      repeat: "off",
      stop_after_current: false,
    },
    stream_info: { codec: "", bit_rate: 0, sample_rate: 0, channels: 0 },
    queue: [],
    equalizer: {
      enabled: false,
      auto_headroom: false,
      preamp_db: 0,
      gains_db: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      current_preset: null,
    },
    replay_gain: {
      mode: "off",
      preamp_db: 0,
      fallback_db: 0,
      prevent_clipping: false,
    },
    sleep_timer: {
      mode: "off",
      remaining_seconds: 0,
      fading: false,
    },
    scrobble: {
      enabled: false,
      private_mode: false,
      pending_count: 0,
      accounts: [],
      error: null,
    },
  },
};

const api = new ApiClient(state.config);
const $ = (id) => document.getElementById(id);

// DOM references
const dom = {
  btnConnection: $("btn-connection"),
  connLed: $("conn-led"),
  connLabel: $("conn-label"),
  btnOutputPill: $("btn-output-pill"),
  outputPillLabel: $("output-pill-label"),
  streamReadout: $("stream-readout"),
  btnMute: $("btn-mute"),
  volumeSlider: $("volume-slider"),
  volumeReadout: $("volume-readout"),
  btnTheme: $("btn-theme"),

  npCover: $("np-cover"),
  npCoverPlaceholder: $("np-cover-placeholder"),
  npTitle: $("np-title"),
  npArtist: $("np-artist"),
  npAlbum: $("np-album"),
  btnStar: $("btn-star"),
  seekSlider: $("seek-slider"),
  timeElapsed: $("time-elapsed"),
  timeTotal: $("time-total"),
  btnPrev: $("btn-prev"),
  btnPlayPause: $("btn-play-pause"),
  btnStop: $("btn-stop"),
  btnNext: $("btn-next"),
  btnShuffle: $("btn-shuffle"),
  btnRepeat: $("btn-repeat"),
  btnStopAfter: $("btn-stop-after"),

  queueTabCount: $("queue-tab-count"),
  btnQueueShuffle: $("btn-queue-shuffle"),
  btnQueueClear: $("btn-queue-clear"),
  queueList: $("queue-list"),

  searchForm: $("search-form"),
  searchInput: $("search-input"),
  btnSearchClear: $("btn-search-clear"),
  btnLibSync: $("btn-lib-sync"),
  libHomeKinds: $("lib-home-kinds"),
  libContent: $("lib-content"),

  rackBody: document.querySelector(".rack-body"),
  lyricsTrackLabel: $("lyrics-track-label"),
  lyricsSourceBadge: $("lyrics-source-badge"),
  btnLyricsFollow: $("btn-lyrics-follow"),
  lyricsContent: $("lyrics-content"),

  audioDeviceSelect: $("audio-device-select"),
  btnAudioRefresh: $("btn-audio-refresh"),
  audioExclusiveToggle: $("audio-exclusive-toggle"),
  audioGaplessToggle: $("audio-gapless-toggle"),
  eqEnableToggle: $("eq-enable-toggle"),
  eqAutoHeadroomToggle: $("eq-auto-headroom-toggle"),
  eqPresetSelect: $("eq-preset-select"),
  eqBank: $("eq-bank"),
  rgPreampSlider: $("rg-preamp-slider"),
  rgPreampVal: $("rg-preamp-val"),
  rgFallbackSlider: $("rg-fallback-slider"),
  rgFallbackVal: $("rg-fallback-val"),
  rgClipToggle: $("rg-clip-toggle"),

  sysPhase: $("sys-phase"),
  sysServerName: $("sys-server-name"),
  sysServerUrl: $("sys-server-url"),
  sysUserName: $("sys-user-name"),
  sysSyncStatus: $("sys-sync-status"),
  sysPlainHttpBanner: $("sys-plain-http-banner"),
  btnConfirmPlainHttp: $("btn-confirm-plain-http"),
  btnCancelPlainHttp: $("btn-cancel-plain-http"),
  sysProfilesList: $("sys-profiles-list"),
  subsonicLoginForm: $("subsonic-login-form"),
  loginUrl: $("login-url"),
  loginUser: $("login-user"),
  loginPass: $("login-pass"),
  loginPlainHttp: $("login-plain-http"),
  btnSubsonicDisconnect: $("btn-subsonic-disconnect"),
  btnSubsonicForget: $("btn-subsonic-forget"),

  sleepReadout: $("sleep-readout"),
  btnSleepCancel: $("btn-sleep-cancel"),
  scrobbleEnabled: $("scrobble-enabled"),
  scrobblePrivate: $("scrobble-private"),
  scrobblePending: $("scrobble-pending"),
  scrobbleErrorRow: $("scrobble-error-row"),
  scrobbleError: $("scrobble-error"),
  scrobbleAccountsList: $("scrobble-accounts-list"),
  scrobbleAccountForm: $("scrobble-account-form"),
  scrobbleAccUser: $("scrobble-acc-user"),
  scrobbleAccPass: $("scrobble-acc-pass"),
  scrobbleAccSubmit: document.querySelector('#scrobble-account-form button[type="submit"]'),
  scrobbleAccError: $("scrobble-acc-error"),
  sysConnUrl: $("sys-conn-url"),
  sysConnToken: $("sys-conn-token"),
  btnOpenConnModal: $("btn-open-conn-modal"),

  authModal: $("auth-modal"),
  authForm: $("auth-form"),
  authTokenInput: $("auth-token-input"),
  authError: $("auth-error"),
  btnAuthAdvanced: $("btn-auth-advanced"),

  connModal: $("conn-modal"),
  connForm: $("conn-form"),
  connUrlInput: $("conn-url-input"),
  connTokenInput: $("conn-token-input"),
  btnConnClose: $("btn-conn-close"),
  btnConnReset: $("btn-conn-reset"),

  toast: $("toast"),
};

// Utilities
function escHtml(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function fmtTimeMs(ms) {
  const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
  const hrs = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  const pad = (n) => String(n).padStart(2, "0");
  return hrs > 0 ? `${hrs}:${pad(mins)}:${pad(secs)}` : `${mins}:${pad(secs)}`;
}

function fmtSec(sec) {
  const s = Math.max(0, Math.floor(sec || 0));
  const mins = Math.floor(s / 60);
  const rem = s % 60;
  return `${mins}:${String(rem).padStart(2, "0")}`;
}

function fmtDb(val) {
  const n = Number(val) || 0;
  return `${n > 0 ? "+" : ""}${n.toFixed(1)}`;
}

function setSliderFill(el, value, min = 0, max = 100) {
  const span = max - min;
  const pct = span > 0 ? Math.max(0, Math.min(100, ((value - min) / span) * 100)) : 0;
  el.style.setProperty("--fill-pct", `${pct.toFixed(1)}%`);
}

let toastTimer = null;
function showToast(msg) {
  dom.toast.textContent = msg;
  dom.toast.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => dom.toast.classList.add("hidden"), 2600);
}

function applyTheme(theme) {
  state.theme = theme === "light" ? "light" : "dark";
  if (state.theme === "light") {
    document.documentElement.setAttribute("data-theme", "light");
    dom.btnTheme.textContent = "Dark";
  } else {
    document.documentElement.removeAttribute("data-theme");
    dom.btnTheme.textContent = "Light";
  }
}

function setConnStatus(status, label) {
  state.connStatus = status;
  dom.connLed.className = `led ${status}`;
  dom.connLabel.textContent = label;
}

function switchTab(tabName) {
  state.activeTab = tabName;
  document.querySelectorAll(".rack-tab").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.tab === tabName);
  });
  document.querySelectorAll(".rack-view").forEach((panel) => {
    panel.classList.toggle("active", panel.id === `tab-${tabName}`);
  });
  if (tabName === "lyrics" && isSyncedLyricsActive()) {
    updateLyricsSync(!state.lyrics.autoScrollPaused);
  }
  syncLyricsRaf();
}

// Modals
function openAuthModal(errMsg = "") {
  dom.authTokenInput.value = state.config.token || "";
  if (errMsg) {
    dom.authError.textContent = errMsg;
    dom.authError.classList.remove("hidden");
  } else {
    dom.authError.classList.add("hidden");
  }
  dom.authModal.classList.remove("hidden");
  dom.authTokenInput.focus();
}

function closeAuthModal() {
  dom.authModal.classList.add("hidden");
}

function openConnModal() {
  dom.connUrlInput.value = state.config.serverUrl;
  dom.connTokenInput.value = state.config.token;
  dom.connModal.classList.remove("hidden");
  dom.connUrlInput.focus();
}

function closeConnModal() {
  dom.connModal.classList.add("hidden");
}

// Renderers
function renderStatusStrip() {
  const p = state.snapshot.player;
  const si = state.snapshot.stream_info;

  const parts = [];
  if (si && si.codec) parts.push(si.codec.toUpperCase());
  if (si && si.sample_rate > 0) parts.push(`${(si.sample_rate / 1000).toFixed(1)} kHz`);
  if (si && si.bit_rate > 0) {
    const kbps = Math.round(si.bit_rate / 1000);
    if (kbps > 0) parts.push(`${kbps} kbps`);
  }
  if (si && si.channels > 0) parts.push(`${si.channels} ch`);
  if (parts.length > 0) {
    dom.streamReadout.textContent = parts.join(" · ");
    dom.streamReadout.classList.remove("hidden");
  } else {
    dom.streamReadout.textContent = "";
    dom.streamReadout.classList.add("hidden");
  }

  const activeDev = state.audioOutput.active_device;
  const devObj = state.audioOutput.devices.find((d) => d.name === activeDev);
  dom.outputPillLabel.textContent = devObj ? devObj.description || devObj.name : activeDev || "Default";

  const vol = p.muted ? 0 : (p.volume ?? 100);
  dom.volumeSlider.value = String(vol);
  dom.volumeReadout.textContent = p.muted ? "Muted" : `${vol}%`;
  dom.btnMute.classList.toggle("active", Boolean(p.muted) || vol === 0);
}

function getInterpolatedPositionMs() {
  const p = state.snapshot.player;
  const dur = p.duration_ms || 0;
  let pos = p.position_ms || 0;
  if (p.playing && !p.loading) {
    pos += Date.now() - state.lastSyncAtMs;
  }
  if (dur > 0 && pos > dur) pos = dur;
  return Math.max(0, pos);
}

function renderProgress() {
  const p = state.snapshot.player;
  const dur = p.duration_ms || 0;
  const pos = state.isSeeking ? (Number(dom.seekSlider.value) / 1000) * dur : getInterpolatedPositionMs();
  if (!state.isSeeking) {
    const ratio = dur > 0 ? Math.round((pos / dur) * 1000) : 0;
    dom.seekSlider.value = String(ratio);
    setSliderFill(dom.seekSlider, ratio, 0, 1000);
  } else {
    setSliderFill(dom.seekSlider, Number(dom.seekSlider.value), 0, 1000);
  }
  dom.timeElapsed.textContent = fmtTimeMs(pos);
  dom.timeTotal.textContent = fmtTimeMs(dur);
}

function renderDeck() {
  const p = state.snapshot.player;
  const song = p.song;

  if (song) {
    dom.npTitle.textContent = song.title || "Untitled";
    dom.npArtist.textContent = song.artist_name || "—";
    dom.npAlbum.textContent = song.album_name || "—";
    const isStarred = Boolean(song.starred_at);
    dom.btnStar.textContent = isStarred ? "★" : "☆";
    dom.btnStar.classList.toggle("active", isStarred);
    dom.btnStar.disabled = false;

    const url = api.coverUrl(song.cover_art_id, 512);
    if (url) {
      if (dom.npCover.dataset.coverSrc !== url) {
        dom.npCover.dataset.coverSrc = url;
        dom.npCover.src = url;
      }
      dom.npCover.classList.remove("hidden");
      dom.npCoverPlaceholder.classList.add("hidden");
    } else {
      dom.npCover.dataset.coverSrc = "";
      dom.npCover.removeAttribute("src");
      dom.npCover.classList.add("hidden");
      dom.npCoverPlaceholder.classList.remove("hidden");
    }
  } else {
    dom.npTitle.textContent = "Nothing playing";
    dom.npArtist.textContent = "—";
    dom.npAlbum.textContent = "—";
    dom.btnStar.textContent = "☆";
    dom.btnStar.classList.remove("active");
    dom.btnStar.disabled = true;
    dom.npCover.dataset.coverSrc = "";
    dom.npCover.removeAttribute("src");
    dom.npCover.classList.add("hidden");
    dom.npCoverPlaceholder.classList.remove("hidden");
  }

  dom.btnPlayPause.textContent = p.playing ? "Pause" : "Play";
  dom.btnPlayPause.classList.toggle("signal-active", Boolean(p.playing));

  dom.btnShuffle.classList.toggle("active", Boolean(p.shuffle));
  const repeatLabels = { off: "Off", all: "All", one: "One" };
  dom.btnRepeat.textContent = `Repeat: ${repeatLabels[p.repeat] || "Off"}`;
  dom.btnRepeat.classList.toggle("active", p.repeat && p.repeat !== "off");
  dom.btnStopAfter.classList.toggle("active", Boolean(p.stop_after_current));

  renderProgress();
}

function renderQueue() {
  const queue = state.snapshot.queue || [];
  const p = state.snapshot.player || {};
  dom.queueTabCount.textContent = String(queue.length);
  dom.queueTabCount.classList.toggle("hidden", queue.length === 0);

  const queueKey = queue.map((e) => e.id).join(",");
  const currentKey = `${p.current_entry_id}:${p.queue_index}`;

  if (dom.queueList.children.length > 0 && state.lastQueueKey === queueKey) {
    if (queue.length > 0 && state.lastQueueCurrentKey !== currentKey) {
      const rows = dom.queueList.querySelectorAll(".list-row");
      rows.forEach((row, idx) => {
        const entry = queue[idx];
        if (!entry) return;
        const isCurrent = entry.id === p.current_entry_id || idx === p.queue_index;
        row.classList.toggle("current", isCurrent);
      });
      state.lastQueueCurrentKey = currentKey;
    }
    return;
  }

  state.lastQueueKey = queueKey;
  state.lastQueueCurrentKey = currentKey;

  if (queue.length === 0) {
    dom.queueList.innerHTML = `<div class="empty-state">Queue is empty. Add tracks from Library.</div>`;
    return;
  }

  dom.queueList.innerHTML = queue
    .map((entry, idx) => {
      const s = entry.song || {};
      const isCurrent = entry.id === p.current_entry_id || idx === p.queue_index;
      return `
        <div class="list-row ${isCurrent ? "current" : ""}" data-entry-id="${entry.id}" data-index="${idx}">
          <span class="row-num mono-num">${idx + 1}</span>
          <div class="row-main" data-action="play-index">
            <div class="row-title">${escHtml(s.title || "Untitled")}</div>
            <div class="row-sub">${escHtml(s.artist_name || "")}${s.album_name ? ` — ${escHtml(s.album_name)}` : ""}</div>
          </div>
          <div class="row-actions">
            <span class="row-dur mono-num">${fmtTimeMs(s.duration_ms)}</span>
            <button class="key icon xs" type="button" data-action="move-up" title="Move up" ${idx === 0 ? "disabled" : ""}>▲</button>
            <button class="key icon xs" type="button" data-action="move-down" title="Move down" ${idx === queue.length - 1 ? "disabled" : ""}>▼</button>
            <button class="key icon xs danger" type="button" data-action="remove" title="Remove">✕</button>
          </div>
        </div>
      `;
    })
    .join("");
}

function renderAudioDsp() {
  // Audio Output
  const ao = state.audioOutput;
  const deviceKey = (ao.devices || []).map((d) => `${d.name}:${d.description || ""}`).join("|");
  if (dom.audioDeviceSelect.options.length === 0 || state.lastAudioDeviceKey !== deviceKey) {
    const options = [
      `<option value="">System Default</option>`,
      ...(ao.devices || []).map(
        (d) => `<option value="${escHtml(d.name)}">${escHtml(d.description || d.name)}</option>`
      ),
    ];
    dom.audioDeviceSelect.innerHTML = options.join("");
    state.lastAudioDeviceKey = deviceKey;
  }
  dom.audioDeviceSelect.value = ao.active_device || "";
  dom.audioExclusiveToggle.checked = Boolean(ao.exclusive);
  dom.audioGaplessToggle.checked = Boolean(ao.gapless);

  // Equalizer
  const eq = state.snapshot.equalizer || {};
  dom.eqEnableToggle.checked = Boolean(eq.enabled);
  dom.eqAutoHeadroomToggle.checked = Boolean(eq.auto_headroom);

  if (state.eqPresets.length > 0) {
    const presetOpts = [
      `<option value="">Custom</option>`,
      ...state.eqPresets.map(
        (p) =>
          `<option value="${escHtml(p.id)}" ${p.id === eq.current_preset ? "selected" : ""}>${escHtml(
            p.name
          )}</option>`
      ),
    ];
    dom.eqPresetSelect.innerHTML = presetOpts.join("");
  }

  const preampEl = dom.eqBank.querySelector('[data-eq-band="preamp"]');
  if (preampEl) {
    const val = Number(eq.preamp_db) || 0;
    preampEl.value = String(val);
    const valLabel = dom.eqBank.querySelector('[data-eq-val="preamp"]');
    if (valLabel) valLabel.textContent = fmtDb(val);
  }
  const gains = eq.gains_db || [];
  for (let i = 0; i < 10; i++) {
    const fader = dom.eqBank.querySelector(`[data-eq-band="${i}"]`);
    const valLabel = dom.eqBank.querySelector(`[data-eq-val="${i}"]`);
    const val = Number(gains[i]) || 0;
    if (fader) fader.value = String(val);
    if (valLabel) valLabel.textContent = fmtDb(val);
  }

  // ReplayGain
  const rg = state.snapshot.replay_gain || {};
  document.querySelectorAll(".rg-mode").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.rg === (rg.mode || "off"));
  });
  const rgPreamp = Number(rg.preamp_db) || 0;
  const rgFallback = Number(rg.fallback_db) || 0;
  dom.rgPreampSlider.value = String(rgPreamp);
  dom.rgPreampVal.textContent = `${fmtDb(rgPreamp)} dB`;
  dom.rgFallbackSlider.value = String(rgFallback);
  dom.rgFallbackVal.textContent = `${fmtDb(rgFallback)} dB`;
  dom.rgClipToggle.checked = Boolean(rg.prevent_clipping);
}

function formatSessionPhase(phase) {
  switch (phase) {
    case "no_server":
      return "Not connected";
    case "connecting":
      return "Connecting";
    case "connected":
      return "Connected";
    case "awaiting_plain_http":
      return "HTTP confirmation required";
    case "error":
      return "Error";
    default:
      return String(phase || "Not connected").replaceAll("_", " ");
  }
}

function formatSyncPhase(phase) {
  switch (phase) {
    case "idle":
      return "Idle";
    case "syncing":
      return "Syncing";
    case "done":
      return "Up to date";
    case "error":
      return "Error";
    default:
      return String(phase || "Idle").replaceAll("_", " ");
  }
}

function renderSystem() {
  const sess = state.snapshot.session || {};
  dom.sysPhase.textContent = formatSessionPhase(sess.phase || "no_server");
  dom.sysServerName.textContent = sess.server_name || sess.profile_name || "—";
  dom.sysServerUrl.textContent = sess.server_url || "—";
  dom.sysUserName.textContent = sess.user_name || "—";
  dom.sysSyncStatus.textContent = sess.syncing
    ? `${formatSyncPhase(sess.sync_phase)} (${sess.sync_done}/${sess.sync_total})`
    : formatSyncPhase(sess.sync_phase || "idle");

  dom.sysPlainHttpBanner.classList.toggle("hidden", !sess.awaiting_plain_http);

  if (state.profiles.length > 0) {
    dom.sysProfilesList.innerHTML = state.profiles
      .map(
        (prof) =>
          `<button class="key xs profile-chip" type="button" data-url="${escHtml(prof.base_url)}" data-user="${escHtml(
            prof.user_name
          )}" data-plain="${prof.uses_plain_http ? "1" : "0"}">${escHtml(prof.name || prof.user_name)}</button>`
      )
      .join("");
  } else {
    dom.sysProfilesList.innerHTML = "";
  }

  // Sleep Timer
  const st = state.snapshot.sleep_timer || {};
  if (st.mode === "off") {
    dom.sleepReadout.textContent = "Off";
  } else if (st.mode === "time") {
    dom.sleepReadout.textContent = `${fmtSec(st.remaining_seconds)}${st.fading ? " · Fading" : ""}`;
  } else if (st.mode === "end_of_song") {
    dom.sleepReadout.textContent = "End of track";
  } else {
    dom.sleepReadout.textContent = String(st.mode || "Off").replaceAll("_", " ");
  }

  // Scrobbling
  const scr = state.snapshot.scrobble || {};
  dom.scrobbleEnabled.textContent = scr.enabled ? "Enabled" : "Disabled";
  dom.scrobblePrivate.textContent = scr.private_mode ? "Yes" : "No";
  dom.scrobblePending.textContent = String(scr.pending_count ?? 0);
  if (scr.error && scr.error.detail) {
    dom.scrobbleError.textContent = scr.error.detail;
    dom.scrobbleErrorRow.classList.remove("hidden");
  } else {
    dom.scrobbleErrorRow.classList.add("hidden");
  }

  const serverConnected = Boolean(sess?.server_url && sess?.user_name);
  const accountRows = [];
  if (sess.user_name) {
    accountRows.push(`
      <div class="scrobble-account-row">
        <span class="scrobble-account-name">${escHtml(sess.user_name)}</span>
        <span class="scrobble-account-badge">Primary</span>
      </div>
    `);
  }
  for (const account of scr?.accounts ?? []) {
    const idAttr = escHtml(account.id);
    const nameEsc = escHtml(account.user_name);
    accountRows.push(`
      <div class="scrobble-account-row">
        <span class="scrobble-account-name">${nameEsc}</span>
        <div class="scrobble-account-actions">
          <input class="scrobble-account-toggle" type="checkbox" data-scrobble-id="${idAttr}" ${
            account.enabled ? "checked" : ""
          } aria-label="Enable scrobbling for ${nameEsc}">
          <button class="key xs danger" type="button" data-scrobble-remove="${idAttr}" aria-label="Remove ${nameEsc}">×</button>
        </div>
      </div>
    `);
  }
  dom.scrobbleAccountsList.innerHTML = accountRows.join("");
  dom.scrobbleAccUser.disabled = !serverConnected;
  dom.scrobbleAccPass.disabled = !serverConnected;
  if (dom.scrobbleAccSubmit) {
    dom.scrobbleAccSubmit.disabled = !serverConnected;
  }

  // Remote Connection
  dom.sysConnUrl.textContent = state.config.serverUrl;
  dom.sysConnToken.textContent = state.config.token ? "Set" : "None";
}

// Lyrics
let lyricsRafId = null;
let lastProgrammaticLyricsScrollAt = 0;

function isSyncedLyricsActive() {
  const lyr = state.lyrics.lyrics;
  return state.lyrics.status === "found" && Boolean(lyr && lyr.synced && lyr.lines && lyr.lines.length > 0);
}

function updateLyricsFollowButton() {
  const showFollow = isSyncedLyricsActive() && state.lyrics.autoScrollPaused;
  dom.btnLyricsFollow.classList.toggle("hidden", !showFollow);
}

function scrollLyricsLineIntoView(lineEl) {
  if (!lineEl || !dom.rackBody) return;
  lastProgrammaticLyricsScrollAt = Date.now();
  const bodyRect = dom.rackBody.getBoundingClientRect();
  const elRect = lineEl.getBoundingClientRect();
  const targetTop =
    dom.rackBody.scrollTop + (elRect.top - bodyRect.top) - dom.rackBody.clientHeight / 2 + elRect.height / 2;
  dom.rackBody.scrollTo({ top: Math.max(0, targetTop), behavior: "smooth" });
}

function findActiveLyricLineIndex(lines, posMs) {
  let active = -1;
  for (let i = 0; i < lines.length; i += 1) {
    if ((lines[i].start_ms ?? 0) <= posMs) {
      active = i;
    } else {
      break;
    }
  }
  return active;
}

function updateLineCues(lineEl, cues, posMs, isPast, isActive) {
  if (!cues || cues.length === 0) return;
  const cueEls = lineEl.querySelectorAll(".lyrics-cue");
  for (let j = 0; j < cueEls.length && j < cues.length; j += 1) {
    const cueEl = cueEls[j];
    if (isPast) {
      cueEl.classList.add("sung");
      cueEl.classList.remove("active");
    } else if (!isActive) {
      cueEl.classList.remove("sung", "active");
    } else {
      const startMs = cues[j].start_ms ?? 0;
      const endMs = cues[j].end_ms ?? 0;
      const isCurrent = startMs <= posMs && (endMs <= 0 || posMs < endMs);
      const isSung = startMs <= posMs && endMs > 0 && posMs >= endMs;
      cueEl.classList.toggle("active", isCurrent);
      cueEl.classList.toggle("sung", isSung);
    }
  }
}

function updateLyricsSync(forceScroll = false) {
  if (!isSyncedLyricsActive()) return;
  const lines = state.lyrics.lyrics.lines;
  const dur = state.snapshot.player.duration_ms || 0;
  const posMs = state.isSeeking
    ? (Number(dom.seekSlider.value) / 1000) * dur
    : getInterpolatedPositionMs();
  const nextIndex = findActiveLyricLineIndex(lines, posMs);
  const prevIndex = state.lyrics.activeLineIndex;

  if (nextIndex !== prevIndex) {
    const lineEls = dom.lyricsContent.children;
    for (let i = 0; i < lineEls.length; i += 1) {
      const lineEl = lineEls[i];
      const isActive = i === nextIndex;
      const isPast = nextIndex >= 0 && i < nextIndex;
      lineEl.classList.toggle("active", isActive);
      lineEl.classList.toggle("past", isPast);
      updateLineCues(lineEl, lines[i] && lines[i].cues, posMs, isPast, isActive);
    }
    state.lyrics.activeLineIndex = nextIndex;
  } else if (nextIndex >= 0 && lines[nextIndex] && lines[nextIndex].cues && lines[nextIndex].cues.length > 0) {
    const activeEl = dom.lyricsContent.children[nextIndex];
    if (activeEl) {
      updateLineCues(activeEl, lines[nextIndex].cues, posMs, false, true);
    }
  }

  if (
    (forceScroll || nextIndex !== prevIndex) &&
    state.activeTab === "lyrics" &&
    !state.lyrics.autoScrollPaused &&
    nextIndex >= 0
  ) {
    const activeEl = dom.lyricsContent.children[nextIndex];
    if (activeEl) scrollLyricsLineIntoView(activeEl);
  }
}

function stopLyricsRaf() {
  if (lyricsRafId !== null) {
    cancelAnimationFrame(lyricsRafId);
    lyricsRafId = null;
  }
}

function syncLyricsRaf() {
  const shouldRun =
    state.activeTab === "lyrics" &&
    state.snapshot.player.playing &&
    !state.snapshot.player.loading &&
    isSyncedLyricsActive();
  if (!shouldRun) {
    stopLyricsRaf();
    return;
  }
  if (lyricsRafId !== null) return;
  const tick = () => {
    lyricsRafId = null;
    if (
      state.activeTab !== "lyrics" ||
      !state.snapshot.player.playing ||
      state.snapshot.player.loading ||
      !isSyncedLyricsActive()
    ) {
      return;
    }
    if (!state.isSeeking) {
      updateLyricsSync();
    }
    lyricsRafId = requestAnimationFrame(tick);
  };
  lyricsRafId = requestAnimationFrame(tick);
}

function renderLyrics() {
  const song = state.snapshot.player ? state.snapshot.player.song : null;
  dom.lyricsTrackLabel.textContent = song
    ? `${song.title || "Untitled"} — ${song.artist_name || "Unknown"}`
    : "No track";

  const source = state.lyrics.status === "found" && state.lyrics.lyrics ? state.lyrics.lyrics.source : "";
  if (source) {
    dom.lyricsSourceBadge.textContent = source;
    dom.lyricsSourceBadge.classList.remove("hidden");
  } else {
    dom.lyricsSourceBadge.textContent = "";
    dom.lyricsSourceBadge.classList.add("hidden");
  }

  updateLyricsFollowButton();

  if (!song || !song.id) {
    dom.lyricsContent.innerHTML = `<div class="empty-state">No track playing</div>`;
    stopLyricsRaf();
    return;
  }
  if (state.lyrics.loading) {
    dom.lyricsContent.innerHTML = `<div class="empty-state">Loading lyrics...</div>`;
    stopLyricsRaf();
    return;
  }
  if (state.lyrics.status === "failed") {
    dom.lyricsContent.innerHTML = `
      <div class="empty-state lyrics-error">
        <div>${escHtml(state.lyrics.error || "Failed to load lyrics")}</div>
        <button type="button" class="key sm" data-action="retry-lyrics">Retry</button>
      </div>
    `;
    stopLyricsRaf();
    return;
  }
  if (state.lyrics.status === "not_found") {
    dom.lyricsContent.innerHTML = `<div class="empty-state">No lyrics found</div>`;
    stopLyricsRaf();
    return;
  }
  if (state.lyrics.status === "found" && state.lyrics.lyrics) {
    const lines = state.lyrics.lyrics.lines || [];
    if (lines.length === 0) {
      dom.lyricsContent.innerHTML = `<div class="empty-state">No lyrics available</div>`;
      stopLyricsRaf();
      return;
    }
    if (state.lyrics.lyrics.synced) {
      dom.lyricsContent.innerHTML = lines
        .map((line, idx) => {
          const hasCues = line.cues && line.cues.length > 0;
          const body = hasCues
            ? line.cues.map((cue) => `<span class="lyrics-cue">${escHtml(cue.text || "")}</span>`).join("")
            : escHtml(line.text || "\u00A0");
          return `<div class="lyrics-line synced" data-line-index="${idx}" data-start-ms="${line.start_ms ?? 0}" role="button" tabindex="0">${body}</div>`;
        })
        .join("");
      state.lyrics.activeLineIndex = -1;
      updateLyricsSync(true);
    } else {
      dom.lyricsContent.innerHTML = lines
        .map((line) => `<div class="lyrics-line unsynced">${escHtml(line.text || "\u00A0")}</div>`)
        .join("");
    }
    syncLyricsRaf();
    return;
  }

  dom.lyricsContent.innerHTML = `<div class="empty-state">No lyrics</div>`;
  stopLyricsRaf();
}

async function fetchLyricsForSong(song, force = false) {
  if (!song || !song.id) {
    state.lyrics.requestSeq += 1;
    state.lyrics.songId = null;
    state.lyrics.status = "idle";
    state.lyrics.lyrics = null;
    state.lyrics.loading = false;
    state.lyrics.error = null;
    state.lyrics.activeLineIndex = -1;
    state.lyrics.autoScrollPaused = false;
    renderLyrics();
    return;
  }
  if (!force && state.lyrics.songId === song.id && (state.lyrics.loading || state.lyrics.status !== "idle")) {
    return;
  }

  const seq = ++state.lyrics.requestSeq;
  const songId = song.id;
  state.lyrics.songId = songId;
  state.lyrics.status = "loading";
  state.lyrics.lyrics = null;
  state.lyrics.loading = true;
  state.lyrics.error = null;
  state.lyrics.activeLineIndex = -1;
  state.lyrics.autoScrollPaused = false;
  renderLyrics();

  try {
    const res = await api.lyrics({
      songId,
      artist: song.artist_name || "",
      title: song.title || "",
      album: song.album_name || "",
      durationMs: song.duration_ms || state.snapshot.player.duration_ms || 0,
    });
    if (seq !== state.lyrics.requestSeq || state.lyrics.songId !== songId) return;
    if (res && res.status === "found" && res.lyrics) {
      state.lyrics.status = "found";
      state.lyrics.lyrics = res.lyrics;
      state.lyrics.error = null;
    } else if (res && res.status === "not_found") {
      state.lyrics.status = "not_found";
      state.lyrics.lyrics = null;
      state.lyrics.error = null;
    } else {
      state.lyrics.status = "failed";
      state.lyrics.lyrics = null;
      state.lyrics.error = (res && res.error) || "Failed to load lyrics";
    }
  } catch (err) {
    if (seq !== state.lyrics.requestSeq || state.lyrics.songId !== songId) return;
    state.lyrics.status = "failed";
    state.lyrics.lyrics = null;
    state.lyrics.error = err.message || "Failed to load lyrics";
  } finally {
    if (seq === state.lyrics.requestSeq && state.lyrics.songId === songId) {
      state.lyrics.loading = false;
      renderLyrics();
    }
  }
}

function syncLyricsWithCurrentSong() {
  const song = state.snapshot.player ? state.snapshot.player.song : null;
  const nextSongId = song && song.id ? song.id : null;
  if (nextSongId !== state.lyrics.songId) {
    fetchLyricsForSong(song);
  } else {
    updateLyricsSync();
    syncLyricsRaf();
  }
}

function renderAll() {
  renderStatusStrip();
  renderDeck();
  renderQueue();
  renderAudioDsp();
  renderSystem();
  syncLyricsWithCurrentSong();
}

// Equalizer Bank Setup
function initEqBank() {
  const preampHtml = `
    <div class="eq-band preamp">
      <span class="eq-db mono-num" data-eq-val="preamp">0.0</span>
      <div class="eq-fader-wrap">
        <input class="eq-fader" type="range" min="-12" max="12" step="0.5" value="0" data-eq-band="preamp" aria-label="EQ Preamp">
      </div>
      <span class="eq-freq">Pre</span>
    </div>
  `;
  const bandsHtml = EQ_BAND_LABELS.map(
    (label, idx) => `
      <div class="eq-band">
        <span class="eq-db mono-num" data-eq-val="${idx}">0.0</span>
        <div class="eq-fader-wrap">
          <input class="eq-fader" type="range" min="-12" max="12" step="0.5" value="0" data-eq-band="${idx}" aria-label="EQ ${label} Hz">
        </div>
        <span class="eq-freq">${label}</span>
      </div>
    `
  ).join("");
  dom.eqBank.innerHTML = preampHtml + bandsHtml;
}

// Library Rendering & Navigation
function renderSongList(songs) {
  if (!songs || songs.length === 0) {
    return `<div class="empty-state">No tracks found.</div>`;
  }
  return `
    <div class="list-frame">
      ${songs
        .map(
          (s, idx) => `
        <div class="list-row" data-song-id="${escHtml(s.id)}">
          <span class="row-num mono-num">${s.track_number > 0 ? s.track_number : idx + 1}</span>
          <div class="row-main" data-lib-action="play-song" data-song-index="${idx}">
            <div class="row-title">${escHtml(s.title)}</div>
            <div class="row-sub">${escHtml(s.artist_name)}${s.album_name ? ` — ${escHtml(s.album_name)}` : ""}</div>
          </div>
          <div class="row-actions">
            <span class="row-dur mono-num">${fmtTimeMs(s.duration_ms)}</span>
            <button class="key xs" type="button" data-lib-action="next-song" title="Play next">+ Next</button>
            <button class="key xs" type="button" data-lib-action="append-song" title="Append to queue">+ Queue</button>
          </div>
        </div>
      `
        )
        .join("")}
    </div>
  `;
}

function renderAlbumGrid(albums) {
  if (!albums || albums.length === 0) {
    return `<div class="empty-state">No albums found.</div>`;
  }
  return `
    <div class="album-grid">
      ${albums
        .map((a) => {
          const cover = api.coverUrl(a.cover_art_id, 256);
          return `
            <button class="album-card" type="button" data-lib-action="open-album" data-id="${escHtml(a.id)}">
              ${
                cover
                  ? `<img class="album-card-cover" src="${escHtml(cover)}" alt="" loading="lazy">`
                  : `<div class="album-card-cover"></div>`
              }
              <div class="album-card-title">${escHtml(a.name)}</div>
              <div class="album-card-sub">${escHtml(a.artist_name || "")}${a.year > 0 ? ` · ${a.year}` : ""}</div>
            </button>
          `;
        })
        .join("")}
    </div>
  `;
}

let currentSongsContext = [];
let libObserver = null;
let libLoadSeq = 0;

const LIB_PAGE_LIMITS = {
  home: 20,
  albums: 60,
  artists: 100,
  playlists: 100,
  search: 30,
};

function disconnectLibObserver() {
  if (libObserver) {
    libObserver.disconnect();
    libObserver = null;
  }
}

function resetLibPage(mode) {
  state.libPage = {
    mode,
    offset: 0,
    totalCount: null,
    items: [],
    searchArtists: [],
    searchAlbums: [],
    searchSongs: [],
    loading: false,
    hasMore: false,
  };
}

function appendUniqueById(target, incoming) {
  const seen = new Set(target.map((x) => x.id));
  for (const item of incoming || []) {
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    target.push(item);
  }
}

function renderLibFooter() {
  const lp = state.libPage;
  if (lp.mode === "search") {
    if (!lp.hasMore) return "";
    const count = lp.searchArtists.length + lp.searchAlbums.length + lp.searchSongs.length;
    return `
      <div class="lib-footer">
        <span class="mono-num">Showing ${count} results</span>
        <button id="btn-lib-more" class="key sm" type="button"${lp.loading ? " disabled" : ""}>${
          lp.loading ? "Loading..." : "Load more"
        }</button>
      </div>
      <div id="lib-scroll-sentinel" class="lib-scroll-sentinel" aria-hidden="true"></div>
    `;
  }

  const count = lp.items.length;
  if (count === 0) return "";
  const countText =
    lp.totalCount !== null ? `Showing ${count} of ${lp.totalCount}` : `Showing ${count}`;
  return `
    <div class="lib-footer">
      <span class="mono-num">${countText}</span>
      ${
        lp.hasMore
          ? `<button id="btn-lib-more" class="key sm" type="button"${lp.loading ? " disabled" : ""}>${
              lp.loading ? "Loading..." : "Load more"
            }</button>`
          : ""
      }
    </div>
    ${lp.hasMore ? `<div id="lib-scroll-sentinel" class="lib-scroll-sentinel" aria-hidden="true"></div>` : ""}
  `;
}

function observeLibSentinel() {
  disconnectLibObserver();
  if (!state.libPage.hasMore || state.libView !== "list") return;
  const sentinel = dom.libContent.querySelector("#lib-scroll-sentinel");
  if (!sentinel || !("IntersectionObserver" in window)) return;
  const rackBody = dom.libContent.closest(".rack-body");
  libObserver = new IntersectionObserver(
    (entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        loadMoreLibrary();
      }
    },
    { root: rackBody || null, rootMargin: "160px" }
  );
  libObserver.observe(sentinel);
}

function renderPaginatedLibrary({ preserveScroll = false } = {}) {
  const rackBody = dom.libContent.closest(".rack-body");
  const prevScroll = preserveScroll && rackBody ? rackBody.scrollTop : 0;
  const lp = state.libPage;
  let html = "";

  if (lp.mode === "search") {
    currentSongsContext = lp.searchSongs;
    if (lp.searchArtists.length > 0) {
      html += `<div class="lib-section-label">Artists</div>`;
      html += `<div class="preset-row">${lp.searchArtists
        .map(
          (ar) =>
            `<button class="key sm" type="button" data-lib-action="open-artist" data-id="${escHtml(ar.id)}">${escHtml(
              ar.name
            )}</button>`
        )
        .join("")}</div>`;
    }
    if (lp.searchAlbums.length > 0) {
      html += `<div class="lib-section-label">Albums</div>`;
      html += renderAlbumGrid(lp.searchAlbums);
    }
    if (lp.searchSongs.length > 0) {
      html += `<div class="lib-section-label">Songs</div>`;
      html += renderSongList(lp.searchSongs);
    }
    if (!html) {
      dom.libContent.innerHTML = `<div class="empty-state">No results for "${escHtml(state.searchQuery)}".</div>`;
      disconnectLibObserver();
      return;
    }
    dom.libContent.innerHTML = html + renderLibFooter();
  } else if (lp.mode === "home") {
    if (lp.items.length === 0) {
      dom.libContent.innerHTML = `<div class="empty-state">No albums found.</div>`;
      disconnectLibObserver();
      return;
    }
    dom.libContent.innerHTML = renderAlbumGrid(lp.items) + renderLibFooter();
  } else if (lp.mode === "albums") {
    dom.libContent.innerHTML = renderAlbumGrid(lp.items) + renderLibFooter();
  } else if (lp.mode === "artists") {
    if (lp.items.length === 0) {
      dom.libContent.innerHTML = `<div class="empty-state">No artists found.</div>`;
      disconnectLibObserver();
      return;
    }
    dom.libContent.innerHTML = `
      <div class="list-frame">
        ${lp.items
          .map(
            (ar, idx) => `
          <div class="list-row">
            <span class="row-num mono-num">${idx + 1}</span>
            <div class="row-main" data-lib-action="open-artist" data-id="${escHtml(ar.id)}">
              <div class="row-title">${escHtml(ar.name)}</div>
              <div class="row-sub">${ar.album_count} album${ar.album_count === 1 ? "" : "s"}</div>
            </div>
            <div class="row-actions">
              <button class="key xs" type="button" data-lib-action="open-artist" data-id="${escHtml(ar.id)}">Open</button>
            </div>
          </div>
        `
          )
          .join("")}
      </div>
      ${renderLibFooter()}
    `;
  } else if (lp.mode === "playlists") {
    if (lp.items.length === 0) {
      dom.libContent.innerHTML = `<div class="empty-state">No playlists found.</div>`;
      disconnectLibObserver();
      return;
    }
    dom.libContent.innerHTML = `
      <div class="list-frame">
        ${lp.items
          .map(
            (pl, idx) => `
          <div class="list-row">
            <span class="row-num mono-num">${idx + 1}</span>
            <div class="row-main" data-lib-action="open-playlist" data-id="${escHtml(pl.id)}">
              <div class="row-title">${escHtml(pl.name)}</div>
              <div class="row-sub">${pl.song_count} tracks · ${fmtTimeMs(pl.duration_ms)}</div>
            </div>
            <div class="row-actions">
              <button class="key xs" type="button" data-lib-action="play-playlist" data-id="${escHtml(pl.id)}">Play</button>
              <button class="key xs" type="button" data-lib-action="queue-playlist" data-id="${escHtml(pl.id)}">+ Queue</button>
            </div>
          </div>
        `
          )
          .join("")}
      </div>
      ${renderLibFooter()}
    `;
  }

  if (preserveScroll && rackBody) {
    rackBody.scrollTop = prevScroll;
  }
  observeLibSentinel();
}

async function fetchLibraryPage(mode, offset, seq, { force = false } = {}) {
  const limit = LIB_PAGE_LIMITS[mode];
  if (mode === "search") {
    const res = await api.search(state.searchQuery, limit, offset);
    if (seq !== libLoadSeq || state.libView !== "list") return;
    const artists = res.artists || [];
    const albums = res.albums || [];
    const songs = res.songs || [];
    appendUniqueById(state.libPage.searchArtists, artists);
    appendUniqueById(state.libPage.searchAlbums, albums);
    appendUniqueById(state.libPage.searchSongs, songs);
    state.libPage.offset = offset + limit;
    state.libPage.hasMore =
      artists.length === limit || albums.length === limit || songs.length === limit;
    return;
  }

  if (mode === "home") {
    const res = await api.home(state.homeKind, offset === 0 ? force : false, offset, limit);
    if (seq !== libLoadSeq || state.libView !== "list") return;
    const albums = res.albums || [];
    if (offset === 0) state.libPage.items = [];
    appendUniqueById(state.libPage.items, albums);
    state.libPage.offset = offset + albums.length;
    state.libPage.hasMore = albums.length === limit;
    return;
  }

  const res =
    mode === "albums"
      ? await api.albums(offset, limit)
      : mode === "artists"
        ? await api.artists(offset, limit)
        : await api.playlists(offset, limit);
  if (seq !== libLoadSeq || state.libView !== "list") return;
  const items = res.items || [];
  const totalCount = typeof res.total_count === "number" ? res.total_count : null;
  state.libPage.items = offset === 0 ? items : [...state.libPage.items, ...items];
  state.libPage.totalCount = totalCount;
  state.libPage.offset = offset + items.length;
  state.libPage.hasMore =
    items.length > 0 &&
    (totalCount !== null ? state.libPage.items.length < totalCount : items.length === limit);
}

async function loadMoreLibrary() {
  const lp = state.libPage;
  if (lp.loading || !lp.hasMore || state.libView !== "list") return;
  const mode = lp.mode;
  if (!LIB_PAGE_LIMITS[mode]) return;

  const seq = libLoadSeq;
  lp.loading = true;
  const moreBtn = dom.libContent.querySelector("#btn-lib-more");
  if (moreBtn) {
    moreBtn.disabled = true;
    moreBtn.textContent = "Loading...";
  }

  try {
    await fetchLibraryPage(mode, lp.offset, seq);
    if (seq !== libLoadSeq || state.libView !== "list") return;
    lp.loading = false;
    renderPaginatedLibrary({ preserveScroll: true });
  } catch (err) {
    if (seq !== libLoadSeq) return;
    lp.loading = false;
    showToast(err.message);
    if (moreBtn && moreBtn.isConnected) {
      moreBtn.disabled = false;
      moreBtn.textContent = "Load more";
    }
  }
}

async function loadLibraryView({ force = false } = {}) {
  state.libView = "list";
  state.libCurrentView = { type: "list" };
  disconnectLibObserver();
  const seq = ++libLoadSeq;

  dom.libHomeKinds.classList.toggle("hidden", Boolean(state.searchQuery) || state.libSubtab !== "home");
  dom.btnSearchClear.classList.toggle("hidden", !state.searchQuery);

  try {
    if (state.searchQuery) {
      resetLibPage("search");
      state.libPage.loading = true;
      await fetchLibraryPage("search", 0, seq);
      if (seq !== libLoadSeq || state.libView !== "list") return;
      state.libPage.loading = false;
      renderPaginatedLibrary();
      return;
    }

    if (state.libSubtab === "home") {
      resetLibPage("home");
      state.libPage.loading = true;
      await fetchLibraryPage("home", 0, seq, { force });
      if (seq !== libLoadSeq || state.libView !== "list") return;
      state.libPage.loading = false;
      renderPaginatedLibrary();
    } else if (state.libSubtab === "albums" || state.libSubtab === "artists" || state.libSubtab === "playlists") {
      resetLibPage(state.libSubtab);
      state.libPage.loading = true;
      await fetchLibraryPage(state.libSubtab, 0, seq);
      if (seq !== libLoadSeq || state.libView !== "list") return;
      state.libPage.loading = false;
      renderPaginatedLibrary();
    } else if (state.libSubtab === "radio") {
      resetLibPage("radio");
      const stations = await api.radio();
      if (seq !== libLoadSeq || state.libView !== "list") return;
      if (!stations || stations.length === 0) {
        dom.libContent.innerHTML = `<div class="empty-state">No internet radio stations configured.</div>`;
        return;
      }
      dom.libContent.innerHTML = `
        <div class="list-frame">
          ${stations
            .map(
              (st, idx) => `
            <div class="list-row">
              <span class="row-num mono-num">${idx + 1}</span>
              <div class="row-main" data-lib-action="play-radio" data-id="${escHtml(st.id)}">
                <div class="row-title">${escHtml(st.name)}</div>
                <div class="row-sub mono-num">${escHtml(st.stream_url)}</div>
              </div>
              <div class="row-actions">
                <button class="key xs" type="button" data-lib-action="play-radio" data-id="${escHtml(st.id)}">Play</button>
              </div>
            </div>
          `
            )
            .join("")}
        </div>
      `;
    }
  } catch (err) {
    if (seq !== libLoadSeq) return;
    state.libPage.loading = false;
    dom.libContent.innerHTML = `<div class="empty-state">${escHtml(err.message)}</div>`;
  }
}

function renderDetailError(message) {
  dom.libContent.innerHTML = `
    <div class="toolbar">
      <button class="key sm" type="button" data-lib-action="back">&lt; Back</button>
    </div>
    <div class="empty-state">${escHtml(message || "Failed to load details.")}</div>
  `;
}

async function openAlbumDetail(albumId, { push = true } = {}) {
  if (push) {
    state.libStack.push(state.libCurrentView || { type: "list" });
  }
  state.libView = "detail";
  state.libCurrentView = { type: "album", id: albumId };
  disconnectLibObserver();

  try {
    const res = await api.albumDetail(albumId);
    const album = res.album;
    const songs = res.songs || [];
    currentSongsContext = songs;
    const cover = api.coverUrl(album.cover_art_id, 256);
    dom.libContent.innerHTML = `
      <div class="toolbar">
        <button class="key sm" type="button" data-lib-action="back">&lt; Back</button>
        <div class="toolbar-actions">
          <button class="key sm signal-active" type="button" data-lib-action="play-all">Play all</button>
          <button class="key sm" type="button" data-lib-action="shuffle-all">Shuffle</button>
          <button class="key sm" type="button" data-lib-action="append-all">+ Queue</button>
        </div>
      </div>
      <div class="detail-banner">
        ${cover ? `<img class="detail-cover" src="${escHtml(cover)}" alt="">` : `<div class="detail-cover"></div>`}
        <div class="detail-info">
          <div class="np-title">${escHtml(album.name)}</div>
          <div class="np-artist">${escHtml(album.artist_name)}</div>
          <div class="np-album mono-num">${album.year > 0 ? `${album.year} · ` : ""}${songs.length} tracks · ${fmtTimeMs(album.duration_ms)}</div>
        </div>
      </div>
      ${renderSongList(songs)}
    `;
  } catch (err) {
    renderDetailError(err.message);
  }
}

async function openArtistDetail(artistId, { push = true } = {}) {
  if (push) {
    state.libStack.push(state.libCurrentView || { type: "list" });
  }
  state.libView = "detail";
  state.libCurrentView = { type: "artist", id: artistId };
  disconnectLibObserver();

  try {
    const res = await api.artistDetail(artistId);
    const artist = res.artist;
    const albums = res.albums || [];
    const bio =
      ((res.info && ((res.info.info && res.info.info.biography) || res.info.biography)) || "").trim();
    dom.libContent.innerHTML = `
      <div class="toolbar">
        <button class="key sm" type="button" data-lib-action="back">&lt; Back</button>
        <span class="section-title">${escHtml((artist && artist.name) || "Artist")}</span>
      </div>
      ${bio ? `<div class="artist-bio">${escHtml(bio)}</div>` : ""}
      ${renderAlbumGrid(albums)}
    `;
  } catch (err) {
    renderDetailError(err.message);
  }
}

async function openPlaylistDetail(playlistId, { push = true } = {}) {
  if (push) {
    state.libStack.push(state.libCurrentView || { type: "list" });
  }
  state.libView = "detail";
  state.libCurrentView = { type: "playlist", id: playlistId };
  disconnectLibObserver();

  try {
    const res = await api.playlistDetail(playlistId);
    const pl = res.playlist;
    const songs = res.songs || [];
    currentSongsContext = songs;
    dom.libContent.innerHTML = `
      <div class="toolbar">
        <button class="key sm" type="button" data-lib-action="back">&lt; Back</button>
        <div class="toolbar-actions">
          <button class="key sm signal-active" type="button" data-lib-action="play-playlist" data-id="${escHtml(pl.id)}">Play all</button>
          <button class="key sm" type="button" data-lib-action="shuffle-all">Shuffle</button>
          <button class="key sm" type="button" data-lib-action="queue-playlist" data-id="${escHtml(pl.id)}">+ Queue</button>
        </div>
      </div>
      <div class="detail-banner">
        <div class="detail-info">
          <div class="np-title">${escHtml(pl.name)}</div>
          <div class="np-album mono-num">${songs.length} tracks · ${fmtTimeMs(pl.duration_ms)}</div>
        </div>
      </div>
      ${renderSongList(songs)}
    `;
  } catch (err) {
    renderDetailError(err.message);
  }
}

// WebSocket & Bootstrap
function handleWsEvent(msg) {
  if (!msg || !msg.event) return;
  const { event, data } = msg;
  switch (event) {
    case "snapshot":
      state.snapshot = { ...state.snapshot, ...data };
      state.lastSyncAtMs = Date.now();
      renderAll();
      break;
    case "session":
      state.snapshot.session = data;
      renderSystem();
      break;
    case "player": {
      const prev = state.snapshot.player || {};
      state.snapshot.player = data;
      state.lastSyncAtMs = Date.now();
      renderStatusStrip();
      renderDeck();
      if (
        !data ||
        prev.current_entry_id !== data.current_entry_id ||
        prev.queue_index !== data.queue_index
      ) {
        renderQueue();
      }
      syncLyricsWithCurrentSong();
      break;
    }
    case "play_began":
      if (data) state.snapshot.player.song = data;
      state.snapshot.player.playing = true;
      state.lastSyncAtMs = Date.now();
      renderDeck();
      syncLyricsWithCurrentSong();
      break;
    case "play_ended":
      state.snapshot.player.playing = false;
      renderDeck();
      syncLyricsRaf();
      break;
    case "seeked":
      if (data && typeof data.position_ms === "number") {
        state.snapshot.player.position_ms = data.position_ms;
        state.lastSyncAtMs = Date.now();
        renderProgress();
        updateLyricsSync();
      }
      break;
    case "stream_info":
      state.snapshot.stream_info = data;
      renderStatusStrip();
      break;
    case "queue":
      state.snapshot.queue = (data && data.entries) || [];
      renderQueue();
      break;
    case "equalizer":
      state.snapshot.equalizer = data;
      renderAudioDsp();
      break;
    case "replay_gain":
      state.snapshot.replay_gain = data;
      renderAudioDsp();
      break;
    case "sleep_timer":
      state.snapshot.sleep_timer = data;
      renderSystem();
      break;
    case "sleep_timer_finished":
      state.snapshot.sleep_timer = { mode: "off", remaining_seconds: 0, fading: false };
      renderSystem();
      break;
    case "scrobble":
      state.snapshot.scrobble = data;
      renderSystem();
      break;
    case "library_changed":
      if (state.activeTab === "library" && state.libView === "list") {
        loadLibraryView();
      }
      break;
    case "notice":
      if (data && data.detail) showToast(data.detail);
      break;
    default:
      break;
  }
}

async function refreshSnapshot() {
  try {
    const snap = await api.status();
    state.snapshot = { ...state.snapshot, ...snap };
    state.lastSyncAtMs = Date.now();
    state.httpConnected = true;
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
      setConnStatus("ok", "Connected (HTTP)");
    }
    renderAll();
  } catch (err) {
    state.httpConnected = false;
    if (err instanceof ApiError && err.status === 401) {
      setConnStatus("err", "Auth required");
      openAuthModal("Invalid or missing Bearer token");
    } else {
      setConnStatus("err", "Offline");
    }
  }
}

function startPolling() {
  if (state.pollTimer) return;
  state.pollTimer = setInterval(() => {
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
      refreshSnapshot();
    }
  }, 2000);
}

function stopPolling() {
  if (state.pollTimer) {
    clearInterval(state.pollTimer);
    state.pollTimer = null;
  }
}

function syncAfterCommand(promise) {
  return promise
    .then(() => {
      if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
        setTimeout(refreshSnapshot, 120);
      }
    })
    .catch((e) => showToast(e.message));
}

function disconnectWs() {
  clearTimeout(state.wsTimer);
  state.wsTimer = null;
  if (state.ws) {
    state.ws.close();
    state.ws = null;
  }
}

function handleWsUnavailable() {
  if (state.httpConnected) {
    setConnStatus("ok", "Connected (HTTP)");
    startPolling();
  } else {
    setConnStatus("err", "Offline");
  }
  if (!state.wsTimer) {
    scheduleWsReconnect();
  }
}

function connectWs() {
  disconnectWs();
  if (!state.httpConnected) {
    setConnStatus("warn", "Connecting");
  }
  state.ws = api.openWebSocket({
    onOpen: () => {
      stopPolling();
      state.wsBackoffMs = 1000;
      setConnStatus("ok", "Connected");
    },
    onEvent: handleWsEvent,
    onClose: handleWsUnavailable,
    onError: handleWsUnavailable,
  });
}

function scheduleWsReconnect() {
  clearTimeout(state.wsTimer);
  const delay = state.wsBackoffMs;
  state.wsBackoffMs = Math.min(15000, Math.round(state.wsBackoffMs * 1.5));
  state.wsTimer = setTimeout(() => {
    connectWs();
  }, delay);
}

async function loadAuxiliaryData() {
  try {
    const [ao, eq, profs] = await Promise.all([
      api.getAudioDevices().catch(() => null),
      api.getEqualizer().catch(() => null),
      api.getProfiles().catch(() => null),
    ]);
    if (ao) state.audioOutput = ao;
    if (eq && eq.presets) state.eqPresets = eq.presets;
    if (profs && profs.profiles) state.profiles = profs.profiles;
    renderStatusStrip();
    renderAudioDsp();
    renderSystem();
  } catch {
    // Non-fatal
  }
}

async function bootstrap() {
  applyTheme(state.theme);
  initEqBank();
  renderAll();
  setConnStatus("warn", "Checking");

  try {
    const health = await api.health();
    if (health && health.auth_required && !state.config.token) {
      setConnStatus("err", "Auth required");
      openAuthModal();
      return;
    }
  } catch {
    setConnStatus("err", "Offline");
    showToast("Server unreachable");
    return;
  }

  try {
    const snap = await api.status();
    state.snapshot = { ...state.snapshot, ...snap };
    state.lastSyncAtMs = Date.now();
    state.httpConnected = true;
    closeAuthModal();
    renderAll();
    connectWs();
    loadAuxiliaryData();
    loadLibraryView();
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) {
      setConnStatus("err", "Auth required");
      openAuthModal("Invalid or missing Bearer token");
    } else {
      setConnStatus("err", "Offline");
      showToast(err.message);
    }
  }
}

// Event Wiring
function bindEvents() {
  // Theme
  dom.btnTheme.addEventListener("click", () => {
    const next = state.theme === "light" ? "dark" : "light";
    applyTheme(next);
    saveTheme(next);
  });

  // Status strip pills
  dom.btnConnection.addEventListener("click", openConnModal);
  dom.btnOpenConnModal.addEventListener("click", openConnModal);
  dom.btnOutputPill.addEventListener("click", () => switchTab("audio"));

  // Tabs
  document.querySelectorAll(".rack-tab").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });

  // Volume & Mute
  dom.volumeSlider.addEventListener("input", () => {
    const vol = Number(dom.volumeSlider.value);
    setSliderFill(dom.volumeSlider, vol, 0, 100);
    dom.volumeReadout.textContent = `${vol}%`;
  });
  dom.volumeSlider.addEventListener("change", () => {
    const vol = Number(dom.volumeSlider.value);
    if (vol > 0) state.lastVolume = vol;
    api.setVolume(vol).catch((e) => showToast(e.message));
  });
  dom.btnMute.addEventListener("click", () => {
    const p = state.snapshot.player;
    const isMuted = Boolean(p.muted) || p.volume === 0;
    const target = isMuted ? Math.max(10, state.lastVolume || 80) : 0;
    if (!isMuted && p.volume > 0) state.lastVolume = p.volume;
    api.setVolume(target).catch((e) => showToast(e.message));
  });

  // Deck Transport
  dom.btnPrev.addEventListener("click", () => syncAfterCommand(api.previous()));
  dom.btnPlayPause.addEventListener("click", () => syncAfterCommand(api.toggle()));
  dom.btnStop.addEventListener("click", () => syncAfterCommand(api.stop()));
  dom.btnNext.addEventListener("click", () => syncAfterCommand(api.next()));

  dom.btnShuffle.addEventListener("click", () => {
    syncAfterCommand(api.setModes({ shuffle: !state.snapshot.player.shuffle }));
  });
  dom.btnRepeat.addEventListener("click", () => {
    const order = ["off", "all", "one"];
    const cur = state.snapshot.player.repeat || "off";
    const next = order[(order.indexOf(cur) + 1) % order.length];
    syncAfterCommand(api.setModes({ repeat: next }));
  });
  dom.btnStopAfter.addEventListener("click", () => {
    syncAfterCommand(api.setModes({ stop_after_current: !state.snapshot.player.stop_after_current }));
  });
  dom.btnStar.addEventListener("click", () => {
    const song = state.snapshot.player.song;
    if (!song) return;
    const starred = !Boolean(song.starred_at);
    api.star("song", song.id, starred).catch((e) => showToast(e.message));
  });

  // Scrub bar
  dom.seekSlider.addEventListener("input", () => {
    state.isSeeking = true;
    renderProgress();
    updateLyricsSync();
  });
  dom.seekSlider.addEventListener("change", () => {
    const dur = state.snapshot.player.duration_ms || 0;
    const posMs = (Number(dom.seekSlider.value) / 1000) * dur;
    state.isSeeking = false;
    api.seek(posMs).catch((e) => showToast(e.message));
  });

  // Lyrics interactions
  dom.lyricsContent.addEventListener("click", (evt) => {
    const retryBtn = evt.target.closest('[data-action="retry-lyrics"]');
    if (retryBtn) {
      const song = state.snapshot.player ? state.snapshot.player.song : null;
      if (song) fetchLyricsForSong(song, true);
      return;
    }
    const lineEl = evt.target.closest(".lyrics-line.synced");
    if (!lineEl) return;
    const startMs = Number(lineEl.dataset.startMs);
    if (!Number.isFinite(startMs)) return;
    state.lyrics.autoScrollPaused = false;
    updateLyricsFollowButton();
    api.seek(startMs).catch((e) => showToast(e.message));
  });
  dom.lyricsContent.addEventListener("keydown", (evt) => {
    if (evt.key !== "Enter" && evt.key !== " ") return;
    const lineEl = evt.target.closest(".lyrics-line.synced");
    if (!lineEl) return;
    evt.preventDefault();
    const startMs = Number(lineEl.dataset.startMs);
    if (!Number.isFinite(startMs)) return;
    state.lyrics.autoScrollPaused = false;
    updateLyricsFollowButton();
    api.seek(startMs).catch((e) => showToast(e.message));
  });
  dom.btnLyricsFollow.addEventListener("click", () => {
    state.lyrics.autoScrollPaused = false;
    updateLyricsFollowButton();
    if (isSyncedLyricsActive() && state.lyrics.activeLineIndex >= 0) {
      const activeEl = dom.lyricsContent.children[state.lyrics.activeLineIndex];
      if (activeEl) scrollLyricsLineIntoView(activeEl);
    }
  });
  if (dom.rackBody) {
    const pauseLyricsFollow = () => {
      if (state.activeTab !== "lyrics" || !isSyncedLyricsActive()) return;
      if (Date.now() - lastProgrammaticLyricsScrollAt <= 500) return;
      if (!state.lyrics.autoScrollPaused) {
        state.lyrics.autoScrollPaused = true;
        updateLyricsFollowButton();
      }
    };
    dom.rackBody.addEventListener("wheel", () => {
      if (state.activeTab === "lyrics" && isSyncedLyricsActive() && !state.lyrics.autoScrollPaused) {
        state.lyrics.autoScrollPaused = true;
        updateLyricsFollowButton();
      }
    }, { passive: true });
    dom.rackBody.addEventListener("touchstart", () => {
      if (state.activeTab === "lyrics" && isSyncedLyricsActive() && !state.lyrics.autoScrollPaused) {
        state.lyrics.autoScrollPaused = true;
        updateLyricsFollowButton();
      }
    }, { passive: true });
    dom.rackBody.addEventListener("scroll", pauseLyricsFollow, { passive: true });
  }

  // Queue actions
  dom.btnQueueClear.addEventListener("click", () => syncAfterCommand(api.queueClear()));
  dom.btnQueueShuffle.addEventListener("click", () => {
    const ids = (state.snapshot.queue || []).map((e) => e.song && e.song.id).filter(Boolean);
    if (ids.length === 0) return;
    syncAfterCommand(api.queuePlay(ids, 0, true));
  });
  dom.queueList.addEventListener("click", (evt) => {
    const btn = evt.target.closest("[data-action]");
    if (!btn) return;
    const row = btn.closest(".list-row");
    if (!row) return;
    const idx = Number(row.dataset.index);
    const entryId = Number(row.dataset.entryId);
    const action = btn.dataset.action;
    if (action === "play-index") {
      syncAfterCommand(api.queuePlayIndex(idx));
    } else if (action === "move-up" && idx > 0) {
      syncAfterCommand(api.queueMove(entryId, idx - 1));
    } else if (action === "move-down") {
      syncAfterCommand(api.queueMove(entryId, idx + 1));
    } else if (action === "remove") {
      syncAfterCommand(api.queueRemove([entryId]));
    }
  });

  // Library search & subtabs
  dom.searchForm.addEventListener("submit", (evt) => {
    evt.preventDefault();
    state.searchQuery = dom.searchInput.value.trim();
    state.libStack = [];
    loadLibraryView();
  });
  dom.btnSearchClear.addEventListener("click", () => {
    dom.searchInput.value = "";
    state.searchQuery = "";
    state.libStack = [];
    loadLibraryView();
  });
  document.querySelectorAll(".lib-subtab").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.searchQuery = "";
      dom.searchInput.value = "";
      state.libSubtab = btn.dataset.subtab;
      state.libStack = [];
      document.querySelectorAll(".lib-subtab").forEach((b) => b.classList.toggle("active", b === btn));
      loadLibraryView();
    });
  });
  document.querySelectorAll(".home-kind").forEach((btn) => {
    btn.addEventListener("click", () => {
      const wasActive =
        state.libSubtab === "home" && state.homeKind === btn.dataset.kind && state.libView === "list";
      state.homeKind = btn.dataset.kind;
      state.libStack = [];
      document.querySelectorAll(".home-kind").forEach((b) => b.classList.toggle("active", b === btn));
      loadLibraryView({ force: wasActive });
    });
  });
  dom.btnLibSync.addEventListener("click", async () => {
    try {
      await api.syncLibrary(true);
      showToast("Library sync started");
      if (state.activeTab === "library" && state.libView === "list") {
        if (!state.searchQuery && state.libSubtab === "home") {
          loadLibraryView({ force: true });
        } else {
          loadLibraryView();
        }
      }
    } catch (e) {
      showToast(e.message);
    }
  });

  dom.libContent.addEventListener("click", (evt) => {
    if (evt.target.closest("#btn-lib-more")) {
      loadMoreLibrary();
      return;
    }
    const el = evt.target.closest("[data-lib-action]");
    if (!el) return;
    const action = el.dataset.libAction;
    const id = el.dataset.id;

    if (action === "back") {
      const prev = state.libStack.pop();
      if (!prev || prev.type === "list") {
        loadLibraryView();
      } else if (prev.type === "album") {
        openAlbumDetail(prev.id, { push: false });
      } else if (prev.type === "artist") {
        openArtistDetail(prev.id, { push: false });
      } else if (prev.type === "playlist") {
        openPlaylistDetail(prev.id, { push: false });
      }
    } else if (action === "open-album" && id) {
      openAlbumDetail(id);
    } else if (action === "open-artist" && id) {
      openArtistDetail(id);
    } else if (action === "open-playlist" && id) {
      openPlaylistDetail(id);
    } else if (action === "play-playlist" && id) {
      api.playlistPlay(id, 0, false).catch((e) => showToast(e.message));
    } else if (action === "queue-playlist" && id) {
      api.playlistQueue(id, false).then(() => showToast("Playlist queued")).catch((e) => showToast(e.message));
    } else if (action === "play-radio" && id) {
      api.radioPlay(id).catch((e) => showToast(e.message));
    } else if (action === "play-all") {
      const ids = currentSongsContext.map((s) => s.id);
      if (ids.length) api.queuePlay(ids, 0, false).catch((e) => showToast(e.message));
    } else if (action === "shuffle-all") {
      const ids = currentSongsContext.map((s) => s.id);
      if (ids.length) api.queuePlay(ids, 0, true).catch((e) => showToast(e.message));
    } else if (action === "append-all") {
      const ids = currentSongsContext.map((s) => s.id);
      if (ids.length) api.queueAppend(ids).then(() => showToast("Added to queue")).catch((e) => showToast(e.message));
    } else if (action === "play-song") {
      const idx = Number(el.dataset.songIndex);
      const ids = currentSongsContext.map((s) => s.id);
      if (ids.length) api.queuePlay(ids, idx, false).catch((e) => showToast(e.message));
    } else if (action === "next-song") {
      const songId = el.closest(".list-row")?.dataset.songId;
      if (songId) api.queuePlayNext([songId]).then(() => showToast("Playing next")).catch((e) => showToast(e.message));
    } else if (action === "append-song") {
      const songId = el.closest(".list-row")?.dataset.songId;
      if (songId) api.queueAppend([songId]).then(() => showToast("Added to queue")).catch((e) => showToast(e.message));
    }
  });

  // Audio / DSP
  dom.btnAudioRefresh.addEventListener("click", async () => {
    try {
      state.audioOutput = await api.getAudioDevices();
      renderStatusStrip();
      renderAudioDsp();
      showToast("Audio devices refreshed");
    } catch (e) {
      showToast(e.message);
    }
  });
  dom.audioDeviceSelect.addEventListener("change", async () => {
    try {
      state.audioOutput = await api.putAudioDevice({ device: dom.audioDeviceSelect.value });
      renderStatusStrip();
      renderAudioDsp();
    } catch (e) {
      showToast(e.message);
    }
  });
  dom.audioExclusiveToggle.addEventListener("change", async () => {
    try {
      state.audioOutput = await api.putAudioDevice({ exclusive: dom.audioExclusiveToggle.checked });
      renderAudioDsp();
    } catch (e) {
      showToast(e.message);
    }
  });
  dom.audioGaplessToggle.addEventListener("change", async () => {
    try {
      state.audioOutput = await api.putAudioDevice({ gapless: dom.audioGaplessToggle.checked });
      renderAudioDsp();
    } catch (e) {
      showToast(e.message);
    }
  });

  dom.eqEnableToggle.addEventListener("change", () => {
    api.putEqualizer({ enabled: dom.eqEnableToggle.checked }).catch((e) => showToast(e.message));
  });
  dom.eqAutoHeadroomToggle.addEventListener("change", () => {
    api.putEqualizer({ auto_headroom: dom.eqAutoHeadroomToggle.checked }).catch((e) => showToast(e.message));
  });
  dom.eqPresetSelect.addEventListener("change", () => {
    const id = dom.eqPresetSelect.value;
    if (id) api.putEqualizer({ preset_id: id }).catch((e) => showToast(e.message));
  });
  dom.eqBank.addEventListener("input", (evt) => {
    const fader = evt.target.closest("[data-eq-band]");
    if (!fader) return;
    const key = fader.dataset.eqBand;
    const label = dom.eqBank.querySelector(`[data-eq-val="${key}"]`);
    if (label) label.textContent = fmtDb(fader.value);
  });
  dom.eqBank.addEventListener("change", (evt) => {
    const fader = evt.target.closest("[data-eq-band]");
    if (!fader) return;
    const key = fader.dataset.eqBand;
    const val = Number(fader.value);
    if (key === "preamp") {
      api.putEqualizer({ preamp_db: val }).catch((e) => showToast(e.message));
    } else {
      const idx = Number(key);
      const gains = [...(state.snapshot.equalizer.gains_db || [0, 0, 0, 0, 0, 0, 0, 0, 0, 0])];
      gains[idx] = val;
      api.putEqualizer({ gains_db: gains }).catch((e) => showToast(e.message));
    }
  });

  // ReplayGain
  document.querySelectorAll(".rg-mode").forEach((btn) => {
    btn.addEventListener("click", () => {
      api.putReplayGain({ mode: btn.dataset.rg }).catch((e) => showToast(e.message));
    });
  });
  dom.rgPreampSlider.addEventListener("input", () => {
    dom.rgPreampVal.textContent = `${fmtDb(dom.rgPreampSlider.value)} dB`;
  });
  dom.rgPreampSlider.addEventListener("change", () => {
    api.putReplayGain({ preamp_db: Number(dom.rgPreampSlider.value) }).catch((e) => showToast(e.message));
  });
  dom.rgFallbackSlider.addEventListener("input", () => {
    dom.rgFallbackVal.textContent = `${fmtDb(dom.rgFallbackSlider.value)} dB`;
  });
  dom.rgFallbackSlider.addEventListener("change", () => {
    api.putReplayGain({ fallback_db: Number(dom.rgFallbackSlider.value) }).catch((e) => showToast(e.message));
  });
  dom.rgClipToggle.addEventListener("change", () => {
    api.putReplayGain({ prevent_clipping: dom.rgClipToggle.checked }).catch((e) => showToast(e.message));
  });

  // System: Subsonic & Sleep Timer
  dom.sysProfilesList.addEventListener("click", (evt) => {
    const chip = evt.target.closest(".profile-chip");
    if (!chip) return;
    dom.loginUrl.value = chip.dataset.url || "";
    dom.loginUser.value = chip.dataset.user || "";
    dom.loginPlainHttp.checked = chip.dataset.plain === "1";
    dom.loginPass.focus();
  });
  dom.subsonicLoginForm.addEventListener("submit", async (evt) => {
    evt.preventDefault();
    try {
      await api.loginProfile({
        url: dom.loginUrl.value.trim(),
        user_name: dom.loginUser.value.trim(),
        password: dom.loginPass.value,
        confirm_plain_http: dom.loginPlainHttp.checked,
      });
      dom.loginPass.value = "";
      showToast("Connecting to Subsonic server...");
    } catch (e) {
      showToast(e.message);
    }
  });
  dom.btnConfirmPlainHttp.addEventListener("click", () => api.confirmPlainHttp().catch((e) => showToast(e.message)));
  dom.btnCancelPlainHttp.addEventListener("click", () => api.cancelPlainHttp().catch((e) => showToast(e.message)));
  dom.btnSubsonicDisconnect.addEventListener("click", () => api.disconnectSession().catch((e) => showToast(e.message)));
  dom.btnSubsonicForget.addEventListener("click", () => api.forgetSession().catch((e) => showToast(e.message)));

  document.querySelectorAll(".sleep-preset").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.dataset.sleep;
      const payload = val === "end_of_song" ? { mode: "end_of_song" } : { minutes: Number(val) };
      api.startSleepTimer(payload).catch((e) => showToast(e.message));
    });
  });
  dom.btnSleepCancel.addEventListener("click", () => api.cancelSleepTimer().catch((e) => showToast(e.message)));

  const clearScrobbleAccError = () => {
    dom.scrobbleAccError.textContent = "";
    dom.scrobbleAccError.classList.add("hidden");
  };
  const showScrobbleAccError = (err) => {
    dom.scrobbleAccError.textContent = (err && err.message) || "Request failed";
    dom.scrobbleAccError.classList.remove("hidden");
  };
  const syncScrobbleFallback = () => {
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
      setTimeout(refreshSnapshot, 120);
    }
  };

  dom.scrobbleAccountForm.addEventListener("submit", async (evt) => {
    evt.preventDefault();
    const user_name = dom.scrobbleAccUser.value.trim();
    const password = dom.scrobbleAccPass.value;
    if (!user_name || !password) return;
    clearScrobbleAccError();
    if (dom.scrobbleAccSubmit) dom.scrobbleAccSubmit.disabled = true;
    try {
      const res = await api.addScrobbleAccount({ user_name, password });
      dom.scrobbleAccUser.value = "";
      dom.scrobbleAccPass.value = "";
      if (res && Array.isArray(res.accounts)) {
        state.snapshot.scrobble = { ...state.snapshot.scrobble, accounts: res.accounts };
        renderSystem();
      } else {
        syncScrobbleFallback();
      }
    } catch (err) {
      showScrobbleAccError(err);
    } finally {
      const sess = state.snapshot.session || {};
      if (dom.scrobbleAccSubmit) {
        dom.scrobbleAccSubmit.disabled = !Boolean(sess.server_url && sess.user_name);
      }
    }
  });

  dom.scrobbleAccountsList.addEventListener("change", async (evt) => {
    const toggle = evt.target.closest('input[type="checkbox"][data-scrobble-id]');
    if (!toggle) return;
    const id = toggle.dataset.scrobbleId;
    const checked = toggle.checked;
    clearScrobbleAccError();
    try {
      const res = await api.setScrobbleAccountEnabled(id, checked);
      if (res && Array.isArray(res.accounts)) {
        state.snapshot.scrobble = { ...state.snapshot.scrobble, accounts: res.accounts };
        renderSystem();
      } else {
        syncScrobbleFallback();
      }
    } catch (err) {
      toggle.checked = !checked;
      showScrobbleAccError(err);
    }
  });

  dom.scrobbleAccountsList.addEventListener("click", async (evt) => {
    const btn = evt.target.closest("[data-scrobble-remove]");
    if (!btn) return;
    const id = btn.dataset.scrobbleRemove;
    clearScrobbleAccError();
    try {
      const res = await api.removeScrobbleAccount(id);
      if (res && Array.isArray(res.accounts)) {
        state.snapshot.scrobble = { ...state.snapshot.scrobble, accounts: res.accounts };
        renderSystem();
      } else {
        syncScrobbleFallback();
      }
    } catch (err) {
      showScrobbleAccError(err);
    }
  });

  // Auth & Connection modals
  dom.authForm.addEventListener("submit", (evt) => {
    evt.preventDefault();
    const token = dom.authTokenInput.value.trim();
    state.config = { ...state.config, token };
    saveConfig(state.config);
    api.setConfig(state.config);
    bootstrap();
  });
  dom.btnAuthAdvanced.addEventListener("click", () => {
    closeAuthModal();
    openConnModal();
  });

  dom.btnConnClose.addEventListener("click", closeConnModal);
  dom.btnConnReset.addEventListener("click", () => {
    resetServerUrl();
    dom.connUrlInput.value = defaultServerUrl();
  });
  dom.connForm.addEventListener("submit", (evt) => {
    evt.preventDefault();
    const serverUrl = dom.connUrlInput.value.trim().replace(/\/+$/, "");
    const token = dom.connTokenInput.value.trim();
    state.config = { serverUrl, token, hasCustomUrl: serverUrl !== defaultServerUrl() };
    saveConfig(state.config);
    api.setConfig(state.config);
    closeConnModal();
    bootstrap();
  });
}

// Progress & Sleep Timer Ticker
setInterval(() => {
  if (state.snapshot.player.playing && !state.snapshot.player.loading && !state.isSeeking) {
    renderProgress();
  }
  const st = state.snapshot.sleep_timer;
  if (st && st.mode === "time" && st.remaining_seconds > 0) {
    st.remaining_seconds = Math.max(0, st.remaining_seconds - 1);
    dom.sleepReadout.textContent = `${fmtSec(st.remaining_seconds)}${st.fading ? " · Fading" : ""}`;
  }
}, 1000);

setInterval(() => {
  if (state.snapshot.player.playing && !state.snapshot.player.loading && !state.isSeeking) {
    renderProgress();
    updateLyricsSync();
  }
}, 250);

bindEvents();
bootstrap();
