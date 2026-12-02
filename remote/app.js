(() => {
  "use strict";

  const STORAGE_URL_KEY = "flutterplay_remote_url";
  const STORAGE_TOKEN_KEY = "flutterplay_remote_token";

  function defaultServerUrl() {
    if (window.location.protocol === "http:" || window.location.protocol === "https:") {
      return window.location.origin;
    }
    return "http://127.0.0.1:8765";
  }

  function readInitialConfig() {
    const params = new URLSearchParams(window.location.search);
    const urlToken = params.get("token");
    if (urlToken !== null) {
      localStorage.setItem(STORAGE_TOKEN_KEY, urlToken);
    }
    const serverUrl = (localStorage.getItem(STORAGE_URL_KEY) || defaultServerUrl()).replace(/\/+$/, "");
    const token = localStorage.getItem(STORAGE_TOKEN_KEY) || "";
    return { serverUrl, token };
  }

  const state = {
    config: readInitialConfig(),
    ws: null,
    wsTimer: null,
    wsBackoffMs: 1000,
    connStatus: "disconnected",
    activeTab: "now-playing",
    browseSubtab: "home",
    homeKind: "recent",
    browseDetail: null,
    searchQuery: "",
    isSeeking: false,
    lastVolume: 80,
    eqPresets: [],
    snapshot: {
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
        speed: 1.0,
        shuffle: false,
        repeat: "off",
        stop_after_current: false,
      },
      stream_info: { codec: "", bit_rate: 0, sample_rate: 0, channels: 0 },
      queue: [],
      equalizer: { enabled: false, current_preset: null },
      replay_gain: { mode: "off" },
      sleep_timer: { mode: "off", remaining_seconds: 0 },
      offline: { kind: "online", probing: false },
    },
    lastSyncAtMs: Date.now(),
  };

  // DOM refs
  const $ = (id) => document.getElementById(id);

  const connDot = $("conn-dot");
  const connLabel = $("conn-label");
  const connBtn = $("conn-btn");
  const connPopover = $("conn-popover");
  const connForm = $("conn-form");
  const connClose = $("conn-close");
  const connReset = $("conn-reset");
  const inputServerUrl = $("input-server-url");
  const inputToken = $("input-token");
  const toastEl = $("toast");

  const npCover = $("np-cover");
  const npCoverPlaceholder = $("np-cover-placeholder");
  const npTitle = $("np-title");
  const npArtist = $("np-artist");
  const npAlbum = $("np-album");
  const npStreamBadge = $("np-stream-badge");
  const btnStar = $("btn-star");
  const seekSlider = $("seek-slider");
  const timeElapsed = $("time-elapsed");
  const timeTotal = $("time-total");
  const btnPrev = $("btn-prev");
  const btnPlayPause = $("btn-play-pause");
  const btnNext = $("btn-next");
  const btnStop = $("btn-stop");
  const btnShuffle = $("btn-shuffle");
  const btnRepeat = $("btn-repeat");
  const btnStopAfter = $("btn-stop-after");
  const btnMute = $("btn-mute");
  const volumeSlider = $("volume-slider");
  const volumeLabel = $("volume-label");

  const queueBadge = $("queue-badge");
  const queueTitle = $("queue-title");
  const queueList = $("queue-list");
  const queueCodePanel = $("queue-code-panel");
  const queueCodeInput = $("queue-code-input");
  const queueImportMode = $("queue-import-mode");

  const searchForm = $("search-form");
  const searchInput = $("search-input");
  const browseSubtabs = $("browse-subtabs");
  const browseHomeKinds = $("browse-home-kinds");
  const browseContent = $("browse-content");

  const speedSlider = $("speed-slider");
  const speedLabel = $("speed-label");
  const sleepLabel = $("sleep-label");
  const eqToggle = $("eq-toggle");
  const eqPreset = $("eq-preset");
  const offlineToggle = $("offline-toggle");
  const offlineStatus = $("offline-status");

  let toastTimer = null;
  function showToast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.add("hidden"), 2500);
  }

  function setConnStatus(status, label) {
    state.connStatus = status;
    connDot.className = `conn-dot ${status}`;
    connLabel.textContent = label;
  }

  function coverUrl(coverArtId, size = 512) {
    if (!coverArtId) return "";
    const base = `${state.config.serverUrl}/api/v1/covers/${encodeURIComponent(coverArtId)}?size=${size}`;
    return state.config.token ? `${base}&token=${encodeURIComponent(state.config.token)}` : base;
  }

  async function api(path, options = {}) {
    const url = `${state.config.serverUrl}${path}`;
    const headers = new Headers(options.headers || {});
    if (state.config.token) {
      headers.set("Authorization", `Bearer ${state.config.token}`);
    }
    if (options.body !== undefined && !headers.has("Content-Type")) {
      headers.set("Content-Type", "application/json");
    }
    const resp = await fetch(url, { ...options, headers });
    if (resp.status === 401) {
      setConnStatus("unauthorized", "Auth Required");
      throw new Error("Unauthorized");
    }
    const text = await resp.text();
    let data = null;
    if (text) {
      try {
        data = JSON.parse(text);
      } catch {
        data = text;
      }
    }
    if (!resp.ok) {
      const msg = data && data.error ? data.error : `HTTP ${resp.status}`;
      throw new Error(msg);
    }
    return data;
  }

  function formatMs(ms) {
    const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
    const h = Math.floor(totalSec / 3600);
    const m = Math.floor((totalSec % 3600) / 60);
    const s = totalSec % 60;
    if (h > 0) {
      return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
    }
    return `${m}:${String(s).padStart(2, "0")}`;
  }

  function formatSec(sec) {
    const total = Math.max(0, Math.floor(sec || 0));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${m}:${String(s).padStart(2, "0")}`;
  }

  function currentPositionMs() {
    const p = state.snapshot.player;
    const base = Number(p.position_ms || 0);
    if (!p.playing) return base;
    const elapsed = Math.max(0, Date.now() - state.lastSyncAtMs);
    const speed = Number(p.speed || 1);
    const pos = base + elapsed * speed;
    return p.duration_ms > 0 ? Math.min(pos, p.duration_ms) : pos;
  }

  // Rendering
  function renderNowPlaying() {
    const p = state.snapshot.player;
    const song = p.song;
    const si = state.snapshot.stream_info || {};

    if (song) {
      npTitle.textContent = song.title || "Unknown title";
      npArtist.textContent = song.artist_name || "Unknown artist";
      npAlbum.textContent = song.album_name || "";
      const starred = Boolean(song.starred_at);
      btnStar.textContent = starred ? "★" : "☆";
      btnStar.classList.toggle("starred", starred);
      btnStar.disabled = false;

      if (song.cover_art_id) {
        const src = coverUrl(song.cover_art_id, 512);
        if (npCover.dataset.src !== src) {
          npCover.dataset.src = src;
          npCover.src = src;
        }
        npCover.classList.remove("hidden");
        npCoverPlaceholder.classList.add("hidden");
      } else {
        npCover.classList.add("hidden");
        npCoverPlaceholder.classList.remove("hidden");
      }
    } else {
      npTitle.textContent = "Nothing playing";
      npArtist.textContent = "—";
      npAlbum.textContent = "—";
      btnStar.textContent = "☆";
      btnStar.classList.remove("starred");
      btnStar.disabled = true;
      npCover.classList.add("hidden");
      npCoverPlaceholder.classList.remove("hidden");
    }

    const badgeParts = [];
    if (si.codec) badgeParts.push(si.codec.toUpperCase());
    if (si.sample_rate > 0) badgeParts.push(`${(si.sample_rate / 1000).toFixed(1)} kHz`);
    if (si.channels > 0) badgeParts.push(`${si.channels}ch`);
    if (si.bit_rate > 0) badgeParts.push(`${si.bit_rate} kbps`);
    if (badgeParts.length > 0) {
      npStreamBadge.textContent = badgeParts.join(" • ");
      npStreamBadge.classList.remove("hidden");
    } else {
      npStreamBadge.classList.add("hidden");
    }

    btnPlayPause.textContent = p.playing ? "⏸" : "▶";
    btnShuffle.classList.toggle("active", Boolean(p.shuffle));
    btnStopAfter.classList.toggle("active", Boolean(p.stop_after_current));

    const repeat = p.repeat || "off";
    btnRepeat.textContent = `Repeat: ${repeat === "all" ? "All" : repeat === "one" ? "One" : "Off"}`;
    btnRepeat.classList.toggle("active", repeat !== "off");

    const vol = Number(p.volume ?? 100);
    if (vol > 0) state.lastVolume = vol;
    volumeSlider.value = String(vol);
    volumeLabel.textContent = `${vol}%`;
    btnMute.textContent = p.muted || vol === 0 ? "🔇" : "🔊";

    renderSeek();
  }

  function renderSeek() {
    const p = state.snapshot.player;
    const dur = Number(p.duration_ms || 0);
    const pos = currentPositionMs();
    timeElapsed.textContent = formatMs(pos);
    timeTotal.textContent = formatMs(dur);
    if (!state.isSeeking) {
      seekSlider.max = String(Math.max(dur, 1));
      seekSlider.value = String(Math.min(pos, Math.max(dur, 1)));
    }
  }

  function renderQueue() {
    const entries = state.snapshot.queue || [];
    const currentId = state.snapshot.player.current_entry_id;
    const currentIdx = state.snapshot.player.queue_index;

    queueTitle.textContent = `Queue (${entries.length})`;
    if (entries.length > 0) {
      queueBadge.textContent = String(entries.length);
      queueBadge.classList.remove("hidden");
    } else {
      queueBadge.classList.add("hidden");
    }

    queueList.innerHTML = "";
    if (entries.length === 0) {
      const empty = document.createElement("div");
      empty.className = "muted-text";
      empty.textContent = "Queue is empty.";
      queueList.appendChild(empty);
      return;
    }

    entries.forEach((entry, idx) => {
      const song = entry.song || {};
      const isCurrent = (currentId && entry.id === currentId) || currentIdx === idx;
      const row = document.createElement("div");
      row.className = `list-row${isCurrent ? " active-track" : ""}`;

      const main = document.createElement("div");
      main.className = "row-main";
      main.innerHTML = `
        <div class="row-title">${idx + 1}. ${escapeHtml(song.title || "Unknown")}</div>
        <div class="row-sub">${escapeHtml(song.artist_name || "")}${song.duration_ms ? " • " + formatMs(song.duration_ms) : ""}</div>
      `;
      main.addEventListener("click", () => {
        api(`/api/v1/queue/${idx}/play`, { method: "POST" }).catch((e) => showToast(e.message));
      });

      const actions = document.createElement("div");
      actions.className = "row-actions";

      const upBtn = makeIconBtn("↑", "Move up", () => {
        if (idx === 0) return;
        api("/api/v1/queue/move", {
          method: "POST",
          body: JSON.stringify({ entry_id: entry.id, to: idx - 1 }),
        }).catch((e) => showToast(e.message));
      });
      upBtn.disabled = idx === 0;

      const downBtn = makeIconBtn("↓", "Move down", () => {
        if (idx >= entries.length - 1) return;
        api("/api/v1/queue/move", {
          method: "POST",
          body: JSON.stringify({ entry_id: entry.id, to: idx + 1 }),
        }).catch((e) => showToast(e.message));
      });
      downBtn.disabled = idx >= entries.length - 1;

      const delBtn = makeIconBtn("✕", "Remove", () => {
        api(`/api/v1/queue/${idx}`, { method: "DELETE" }).catch((e) => showToast(e.message));
      });

      actions.append(upBtn, downBtn, delBtn);
      row.append(main, actions);
      queueList.appendChild(row);
    });
  }

  function renderAudio() {
    const p = state.snapshot.player;
    const eq = state.snapshot.equalizer || {};
    const rg = state.snapshot.replay_gain || {};
    const sleep = state.snapshot.sleep_timer || {};
    const offline = state.snapshot.offline || {};

    const speed = Number(p.speed || 1);
    speedSlider.value = String(speed);
    speedLabel.textContent = `${speed.toFixed(2)}x`;
    document.querySelectorAll(".speed-preset").forEach((btn) => {
      btn.classList.toggle("active", Math.abs(Number(btn.dataset.speed) - speed) < 0.01);
    });

    const sleepMode = sleep.mode || "off";
    if (sleepMode === "off") {
      sleepLabel.textContent = "Off";
    } else if (sleepMode === "time") {
      sleepLabel.textContent = formatSec(sleep.remaining_seconds);
    } else if (sleepMode === "end_of_song") {
      sleepLabel.textContent = "End of song";
    } else if (sleepMode === "end_of_album") {
      sleepLabel.textContent = "End of album";
    } else {
      sleepLabel.textContent = sleepMode;
    }

    document.querySelectorAll(".sleep-btn").forEach((btn) => {
      const val = btn.dataset.sleep;
      const active =
        (val === "off" && sleepMode === "off") ||
        (val === sleepMode) ||
        (sleepMode === "time" && Number(val) === Number(sleep.last_minutes));
      btn.classList.toggle("active", active);
    });

    eqToggle.checked = Boolean(eq.enabled);
    if (eq.current_preset && eqPreset.options.length > 0) {
      eqPreset.value = eq.current_preset;
    }

    const rgMode = rg.mode || "off";
    document.querySelectorAll(".rg-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.rg === rgMode);
    });

    const isOffline = offline.kind === "manual" || offline.kind === "automatic";
    offlineToggle.checked = offline.kind === "manual";
    offlineStatus.textContent = isOffline ? `Offline (${offline.kind})` : "Online";
  }

  function renderAll() {
    renderNowPlaying();
    renderQueue();
    renderAudio();
  }

  // Helpers
  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function makeIconBtn(label, title, onClick) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "icon-btn";
    btn.textContent = label;
    btn.title = title;
    btn.setAttribute("aria-label", title);
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      onClick();
    });
    return btn;
  }

  function makeActionBtn(label, title, onClick) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn secondary small";
    btn.textContent = label;
    btn.title = title;
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      onClick();
    });
    return btn;
  }

  // Queue actions for songs / albums / playlists
  function queueSong(songId, mode) {
    if (mode === "play") {
      return api("/api/v1/queue/play", {
        method: "POST",
        body: JSON.stringify({ song_ids: [songId], start: 0 }),
      });
    }
    if (mode === "next") {
      return api("/api/v1/queue/play-next", {
        method: "POST",
        body: JSON.stringify({ song_ids: [songId] }),
      });
    }
    return api("/api/v1/queue/append", {
      method: "POST",
      body: JSON.stringify({ song_ids: [songId] }),
    });
  }

  async function queueAlbum(albumId, mode, preloadedSongs = null) {
    let songs = preloadedSongs;
    if (!songs) {
      const detail = await api(`/api/v1/library/albums/${encodeURIComponent(albumId)}`);
      songs = detail.songs || [];
    }
    const songIds = songs.map((s) => s.id);
    if (songIds.length === 0) {
      showToast("Album has no songs");
      return;
    }
    if (mode === "play") {
      await api("/api/v1/queue/play", {
        method: "POST",
        body: JSON.stringify({ song_ids: songIds, start: 0 }),
      });
    } else if (mode === "next") {
      await api("/api/v1/queue/play-next", {
        method: "POST",
        body: JSON.stringify({ song_ids: songIds }),
      });
    } else {
      await api("/api/v1/queue/append", {
        method: "POST",
        body: JSON.stringify({ song_ids: songIds }),
      });
    }
  }

  function queuePlaylist(playlistId, mode) {
    if (mode === "play") {
      return api(`/api/v1/playlists/${encodeURIComponent(playlistId)}/play`, {
        method: "POST",
        body: JSON.stringify({ start: 0 }),
      });
    }
    return api(`/api/v1/playlists/${encodeURIComponent(playlistId)}/queue`, {
      method: "POST",
      body: JSON.stringify({ next: mode === "next" }),
    });
  }

  function makeSongRow(song, index = null) {
    const row = document.createElement("div");
    row.className = "list-row";
    const main = document.createElement("div");
    main.className = "row-main";
    main.innerHTML = `
      <div class="row-title">${index !== null ? `${index + 1}. ` : ""}${escapeHtml(song.title || "Unknown")}</div>
      <div class="row-sub">${escapeHtml(song.artist_name || "")}${song.album_name ? " • " + escapeHtml(song.album_name) : ""}${song.duration_ms ? " • " + formatMs(song.duration_ms) : ""}</div>
    `;
    main.addEventListener("click", () => {
      queueSong(song.id, "play").catch((e) => showToast(e.message));
    });

    const actions = document.createElement("div");
    actions.className = "row-actions";
    actions.append(
      makeActionBtn("▶", "Play Now", () => queueSong(song.id, "play").catch((e) => showToast(e.message))),
      makeActionBtn("Next", "Play Next", () => queueSong(song.id, "next").then(() => showToast("Queued next")).catch((e) => showToast(e.message))),
      makeActionBtn("+Q", "Append to Queue", () => queueSong(song.id, "append").then(() => showToast("Appended")).catch((e) => showToast(e.message))),
    );
    row.append(main, actions);
    return row;
  }

  function makeAlbumRow(album) {
    const row = document.createElement("div");
    row.className = "list-row";
    if (album.cover_art_id) {
      const img = document.createElement("img");
      img.className = "thumb";
      img.src = coverUrl(album.cover_art_id, 128);
      img.alt = "";
      row.appendChild(img);
    }
    const main = document.createElement("div");
    main.className = "row-main";
    main.innerHTML = `
      <div class="row-title">${escapeHtml(album.name || "Unknown album")}</div>
      <div class="row-sub">${escapeHtml(album.artist_name || "")}${album.year ? " • " + album.year : ""}</div>
    `;
    main.addEventListener("click", () => openAlbum(album.id));

    const actions = document.createElement("div");
    actions.className = "row-actions";
    actions.append(
      makeActionBtn("▶", "Play Now", () => queueAlbum(album.id, "play").catch((e) => showToast(e.message))),
      makeActionBtn("Next", "Play Next", () => queueAlbum(album.id, "next").then(() => showToast("Queued next")).catch((e) => showToast(e.message))),
      makeActionBtn("+Q", "Append to Queue", () => queueAlbum(album.id, "append").then(() => showToast("Appended")).catch((e) => showToast(e.message))),
    );
    row.append(main, actions);
    return row;
  }

  function makePlaylistRow(pl) {
    const row = document.createElement("div");
    row.className = "list-row";
    const main = document.createElement("div");
    main.className = "row-main";
    main.innerHTML = `
      <div class="row-title">${escapeHtml(pl.name || "Playlist")}</div>
      <div class="row-sub">${pl.song_count || 0} songs${pl.owner ? " • " + escapeHtml(pl.owner) : ""}</div>
    `;
    main.addEventListener("click", () => openPlaylist(pl.id));

    const actions = document.createElement("div");
    actions.className = "row-actions";
    actions.append(
      makeActionBtn("▶", "Play Now", () => queuePlaylist(pl.id, "play").catch((e) => showToast(e.message))),
      makeActionBtn("Next", "Play Next", () => queuePlaylist(pl.id, "next").then(() => showToast("Queued next")).catch((e) => showToast(e.message))),
      makeActionBtn("+Q", "Append to Queue", () => queuePlaylist(pl.id, "append").then(() => showToast("Appended")).catch((e) => showToast(e.message))),
    );
    row.append(main, actions);
    return row;
  }

  // Browse loading
  async function loadBrowse() {
    state.browseDetail = null;
    browseHomeKinds.classList.toggle("hidden", state.browseSubtab !== "home" || Boolean(state.searchQuery));
    browseContent.innerHTML = `<div class="muted-text">Loading...</div>`;

    try {
      if (state.searchQuery) {
        const res = await api(`/api/v1/search?q=${encodeURIComponent(state.searchQuery)}`);
        renderSearchResults(res);
        return;
      }

      if (state.browseSubtab === "home") {
        const home = await api(`/api/v1/library/home?kind=${encodeURIComponent(state.homeKind)}`);
        const list = document.createElement("div");
        list.className = "item-list";
        (home.albums || []).forEach((a) => list.appendChild(makeAlbumRow(a)));
        if (!home.albums || home.albums.length === 0) {
          list.innerHTML = `<div class="muted-text">No albums found.</div>`;
        }
        browseContent.innerHTML = "";
        browseContent.appendChild(list);
      } else if (state.browseSubtab === "playlists") {
        const page = await api("/api/v1/playlists?limit=200");
        const list = document.createElement("div");
        list.className = "item-list";
        (page.items || []).forEach((p) => list.appendChild(makePlaylistRow(p)));
        if (!page.items || page.items.length === 0) {
          list.innerHTML = `<div class="muted-text">No playlists found.</div>`;
        }
        browseContent.innerHTML = "";
        browseContent.appendChild(list);
      } else if (state.browseSubtab === "radio") {
        const stations = await api("/api/v1/radio");
        const list = document.createElement("div");
        list.className = "item-list";
        (stations || []).forEach((st) => {
          const row = document.createElement("div");
          row.className = "list-row";
          const main = document.createElement("div");
          main.className = "row-main";
          main.innerHTML = `
            <div class="row-title">${escapeHtml(st.name || "Radio")}</div>
            <div class="row-sub">${escapeHtml(st.stream_url || "")}</div>
          `;
          main.addEventListener("click", () => {
            api(`/api/v1/radio/${encodeURIComponent(st.id)}/play`, { method: "POST" }).catch((e) => showToast(e.message));
          });
          const actions = document.createElement("div");
          actions.className = "row-actions";
          actions.appendChild(makeActionBtn("▶", "Play", () => {
            api(`/api/v1/radio/${encodeURIComponent(st.id)}/play`, { method: "POST" }).catch((e) => showToast(e.message));
          }));
          row.append(main, actions);
          list.appendChild(row);
        });
        if (!stations || stations.length === 0) {
          list.innerHTML = `<div class="muted-text">No radio stations found.</div>`;
        }
        browseContent.innerHTML = "";
        browseContent.appendChild(list);
      }
    } catch (err) {
      browseContent.innerHTML = `<div class="muted-text">${escapeHtml(err.message)}</div>`;
    }
  }

  function renderSearchResults(res) {
    browseContent.innerHTML = "";
    const artists = res.artists || [];
    const albums = res.albums || [];
    const songs = res.songs || [];

    if (artists.length === 0 && albums.length === 0 && songs.length === 0) {
      browseContent.innerHTML = `<div class="muted-text">No results.</div>`;
      return;
    }

    if (artists.length > 0) {
      const h = document.createElement("h3");
      h.className = "section-title";
      h.textContent = "Artists";
      const list = document.createElement("div");
      list.className = "item-list";
      artists.forEach((ar) => {
        const row = document.createElement("div");
        row.className = "list-row";
        const main = document.createElement("div");
        main.className = "row-main";
        main.innerHTML = `
          <div class="row-title">${escapeHtml(ar.name)}</div>
          <div class="row-sub">${ar.album_count || 0} albums</div>
        `;
        main.addEventListener("click", () => openArtist(ar.id));
        row.appendChild(main);
        list.appendChild(row);
      });
      browseContent.append(h, list);
    }

    if (albums.length > 0) {
      const h = document.createElement("h3");
      h.className = "section-title";
      h.textContent = "Albums";
      const list = document.createElement("div");
      list.className = "item-list";
      albums.forEach((al) => list.appendChild(makeAlbumRow(al)));
      browseContent.append(h, list);
    }

    if (songs.length > 0) {
      const h = document.createElement("h3");
      h.className = "section-title";
      h.textContent = "Songs";
      const list = document.createElement("div");
      list.className = "item-list";
      songs.forEach((s) => list.appendChild(makeSongRow(s)));
      browseContent.append(h, list);
    }
  }

  async function openAlbum(albumId) {
    browseHomeKinds.classList.add("hidden");
    browseContent.innerHTML = `<div class="muted-text">Loading...</div>`;
    try {
      const detail = await api(`/api/v1/library/albums/${encodeURIComponent(albumId)}`);
      const album = detail.album || {};
      const songs = detail.songs || [];
      browseContent.innerHTML = "";

      const header = document.createElement("div");
      header.className = "detail-header";
      header.appendChild(makeActionBtn("← Back", "Back", () => loadBrowse()));

      if (album.cover_art_id) {
        const img = document.createElement("img");
        img.className = "detail-cover";
        img.src = coverUrl(album.cover_art_id, 256);
        img.alt = "";
        header.appendChild(img);
      }

      const meta = document.createElement("div");
      meta.className = "detail-meta";
      meta.innerHTML = `<h2>${escapeHtml(album.name || "Album")}</h2><div class="muted-text">${escapeHtml(album.artist_name || "")}</div>`;
      header.appendChild(meta);

      const actions = document.createElement("div");
      actions.className = "row-actions";
      actions.append(
        makeActionBtn("▶ Play", "Play Now", () => queueAlbum(album.id, "play", songs).catch((e) => showToast(e.message))),
        makeActionBtn("Next", "Play Next", () => queueAlbum(album.id, "next", songs).then(() => showToast("Queued next")).catch((e) => showToast(e.message))),
        makeActionBtn("+Q", "Append", () => queueAlbum(album.id, "append", songs).then(() => showToast("Appended")).catch((e) => showToast(e.message))),
      );
      header.appendChild(actions);

      const list = document.createElement("div");
      list.className = "item-list";
      songs.forEach((s, i) => list.appendChild(makeSongRow(s, i)));

      browseContent.append(header, list);
    } catch (err) {
      browseContent.innerHTML = `<div class="muted-text">${escapeHtml(err.message)}</div>`;
    }
  }

  async function openArtist(artistId) {
    browseHomeKinds.classList.add("hidden");
    browseContent.innerHTML = `<div class="muted-text">Loading...</div>`;
    try {
      const detail = await api(`/api/v1/library/artists/${encodeURIComponent(artistId)}`);
      const artist = detail.artist || { name: "Artist" };
      const albums = detail.albums || [];
      browseContent.innerHTML = "";

      const header = document.createElement("div");
      header.className = "detail-header";
      header.appendChild(makeActionBtn("← Back", "Back", () => loadBrowse()));
      const meta = document.createElement("div");
      meta.className = "detail-meta";
      meta.innerHTML = `<h2>${escapeHtml(artist.name || "Artist")}</h2><div class="muted-text">${albums.length} albums</div>`;
      header.appendChild(meta);

      const list = document.createElement("div");
      list.className = "item-list";
      albums.forEach((a) => list.appendChild(makeAlbumRow(a)));
      browseContent.append(header, list);
    } catch (err) {
      browseContent.innerHTML = `<div class="muted-text">${escapeHtml(err.message)}</div>`;
    }
  }

  async function openPlaylist(playlistId) {
    browseHomeKinds.classList.add("hidden");
    browseContent.innerHTML = `<div class="muted-text">Loading...</div>`;
    try {
      const detail = await api(`/api/v1/playlists/${encodeURIComponent(playlistId)}`);
      const pl = detail.playlist || {};
      const songs = detail.songs || [];
      browseContent.innerHTML = "";

      const header = document.createElement("div");
      header.className = "detail-header";
      header.appendChild(makeActionBtn("← Back", "Back", () => loadBrowse()));

      const meta = document.createElement("div");
      meta.className = "detail-meta";
      meta.innerHTML = `<h2>${escapeHtml(pl.name || "Playlist")}</h2><div class="muted-text">${songs.length} songs</div>`;
      header.appendChild(meta);

      const actions = document.createElement("div");
      actions.className = "row-actions";
      actions.append(
        makeActionBtn("▶ Play", "Play Now", () => queuePlaylist(pl.id, "play").catch((e) => showToast(e.message))),
        makeActionBtn("Next", "Play Next", () => queuePlaylist(pl.id, "next").then(() => showToast("Queued next")).catch((e) => showToast(e.message))),
        makeActionBtn("+Q", "Append", () => queuePlaylist(pl.id, "append").then(() => showToast("Appended")).catch((e) => showToast(e.message))),
      );
      header.appendChild(actions);

      const list = document.createElement("div");
      list.className = "item-list";
      songs.forEach((s, i) => list.appendChild(makeSongRow(s, i)));

      browseContent.append(header, list);
    } catch (err) {
      browseContent.innerHTML = `<div class="muted-text">${escapeHtml(err.message)}</div>`;
    }
  }

  // WebSocket & Initial Sync
  function applyWsEvent(msg) {
    if (!msg || !msg.event) return;
    const { event, data } = msg;
    switch (event) {
      case "snapshot":
        state.snapshot = data;
        state.lastSyncAtMs = Date.now();
        renderAll();
        break;
      case "player":
        state.snapshot.player = data;
        state.lastSyncAtMs = Date.now();
        renderNowPlaying();
        renderQueue();
        renderAudio();
        break;
      case "stream_info":
        state.snapshot.stream_info = data;
        renderNowPlaying();
        break;
      case "play_began":
        state.snapshot.player.song = data;
        state.snapshot.player.position_ms = 0;
        state.lastSyncAtMs = Date.now();
        renderNowPlaying();
        break;
      case "play_ended":
        state.snapshot.player.playing = false;
        renderNowPlaying();
        break;
      case "seeked":
        if (data && typeof data.position_ms === "number") {
          state.snapshot.player.position_ms = data.position_ms;
          state.lastSyncAtMs = Date.now();
          renderSeek();
        }
        break;
      case "queue":
        if (data && Array.isArray(data.entries)) {
          state.snapshot.queue = data.entries;
          renderQueue();
        }
        break;
      case "equalizer":
        state.snapshot.equalizer = data;
        renderAudio();
        break;
      case "replay_gain":
        state.snapshot.replay_gain = data;
        renderAudio();
        break;
      case "sleep_timer":
        state.snapshot.sleep_timer = data;
        renderAudio();
        break;
      case "sleep_timer_finished":
        state.snapshot.sleep_timer = { mode: "off", remaining_seconds: 0 };
        renderAudio();
        break;
      case "offline":
        state.snapshot.offline = data;
        renderAudio();
        break;
      default:
        break;
    }
  }

  async function loadEqPresets() {
    try {
      const res = await api("/api/v1/equalizer");
      state.eqPresets = res.presets || [];
      eqPreset.innerHTML = "";
      const customOpt = document.createElement("option");
      customOpt.value = "";
      customOpt.textContent = "Custom";
      eqPreset.appendChild(customOpt);
      state.eqPresets.forEach((p) => {
        const opt = document.createElement("option");
        opt.value = p.id;
        opt.textContent = p.name;
        eqPreset.appendChild(opt);
      });
      if (res.state) {
        state.snapshot.equalizer = res.state;
        renderAudio();
      }
    } catch {
      // Ignore if not connected yet
    }
  }

  function connectWs() {
    clearTimeout(state.wsTimer);
    if (state.ws) {
      try {
        state.ws.onclose = null;
        state.ws.close();
      } catch {
        // ignore
      }
    }

    setConnStatus("connecting", "Connecting...");
    let wsBase;
    try {
      const u = new URL(state.config.serverUrl);
      u.protocol = u.protocol === "https:" ? "wss:" : "ws:";
      u.pathname = "/api/v1/ws";
      if (state.config.token) {
        u.searchParams.set("token", state.config.token);
      }
      wsBase = u.toString();
    } catch {
      setConnStatus("disconnected", "Invalid URL");
      return;
    }

    const ws = new WebSocket(wsBase);
    state.ws = ws;

    ws.onopen = () => {
      state.wsBackoffMs = 1000;
      setConnStatus("connected", "Connected");
      loadEqPresets();
      if (state.activeTab === "browse") {
        loadBrowse();
      }
    };

    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        applyWsEvent(msg);
      } catch {
        // ignore malformed frame
      }
    };

    ws.onerror = () => {
      // Check health/status to distinguish auth failure
      api("/api/v1/status").catch(() => {});
    };

    ws.onclose = () => {
      if (state.connStatus !== "unauthorized") {
        setConnStatus("disconnected", "Disconnected");
      }
      const delay = state.wsBackoffMs;
      state.wsBackoffMs = Math.min(state.wsBackoffMs * 2, 15000);
      state.wsTimer = setTimeout(connectWs, delay);
    };
  }

  // Event listeners: Tabs
  document.querySelectorAll(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const tab = btn.dataset.tab;
      state.activeTab = tab;
      document.querySelectorAll(".tab-btn").forEach((b) => b.classList.toggle("active", b === btn));
      document.querySelectorAll(".tab-panel").forEach((p) => p.classList.toggle("active", p.id === `tab-${tab}`));
      if (tab === "browse" && !browseContent.hasChildNodes()) {
        loadBrowse();
      }
    });
  });

  // Connection popover
  connBtn.addEventListener("click", () => {
    inputServerUrl.value = state.config.serverUrl;
    inputToken.value = state.config.token;
    connPopover.classList.remove("hidden");
    connBtn.setAttribute("aria-expanded", "true");
  });

  function closePopover() {
    connPopover.classList.add("hidden");
    connBtn.setAttribute("aria-expanded", "false");
  }

  connClose.addEventListener("click", closePopover);
  connPopover.addEventListener("click", (e) => {
    if (e.target === connPopover) closePopover();
  });

  connReset.addEventListener("click", () => {
    localStorage.removeItem(STORAGE_URL_KEY);
    localStorage.removeItem(STORAGE_TOKEN_KEY);
    state.config = { serverUrl: defaultServerUrl(), token: "" };
    inputServerUrl.value = state.config.serverUrl;
    inputToken.value = "";
    closePopover();
    connectWs();
  });

  connForm.addEventListener("submit", (e) => {
    e.preventDefault();
    const url = inputServerUrl.value.trim().replace(/\/+$/, "");
    const token = inputToken.value.trim();
    localStorage.setItem(STORAGE_URL_KEY, url);
    localStorage.setItem(STORAGE_TOKEN_KEY, token);
    state.config = { serverUrl: url, token };
    closePopover();
    connectWs();
  });

  // Now Playing controls
  btnPrev.addEventListener("click", () => api("/api/v1/player/previous", { method: "POST" }).catch((e) => showToast(e.message)));
  btnPlayPause.addEventListener("click", () => api("/api/v1/player/toggle", { method: "POST" }).catch((e) => showToast(e.message)));
  btnNext.addEventListener("click", () => api("/api/v1/player/next", { method: "POST" }).catch((e) => showToast(e.message)));
  btnStop.addEventListener("click", () => api("/api/v1/player/stop", { method: "POST" }).catch((e) => showToast(e.message)));

  seekSlider.addEventListener("pointerdown", () => {
    state.isSeeking = true;
  });
  seekSlider.addEventListener("input", () => {
    timeElapsed.textContent = formatMs(Number(seekSlider.value));
  });
  seekSlider.addEventListener("change", () => {
    const pos = Math.round(Number(seekSlider.value));
    state.isSeeking = false;
    state.snapshot.player.position_ms = pos;
    state.lastSyncAtMs = Date.now();
    api("/api/v1/player/seek", {
      method: "POST",
      body: JSON.stringify({ position_ms: pos }),
    }).catch((e) => showToast(e.message));
  });

  let volTimer = null;
  volumeSlider.addEventListener("input", () => {
    const v = Number(volumeSlider.value);
    volumeLabel.textContent = `${v}%`;
    clearTimeout(volTimer);
    volTimer = setTimeout(() => {
      api("/api/v1/player/volume", {
        method: "PUT",
        body: JSON.stringify({ volume: v }),
      }).catch((e) => showToast(e.message));
    }, 60);
  });

  btnMute.addEventListener("click", () => {
    const cur = Number(state.snapshot.player.volume ?? 100);
    const target = cur > 0 ? 0 : state.lastVolume || 80;
    api("/api/v1/player/volume", {
      method: "PUT",
      body: JSON.stringify({ volume: target }),
    }).catch((e) => showToast(e.message));
  });

  btnShuffle.addEventListener("click", () => {
    const next = !state.snapshot.player.shuffle;
    api("/api/v1/player/modes", {
      method: "PUT",
      body: JSON.stringify({ shuffle: next }),
    }).catch((e) => showToast(e.message));
  });

  btnRepeat.addEventListener("click", () => {
    const order = ["off", "all", "one"];
    const cur = state.snapshot.player.repeat || "off";
    const next = order[(order.indexOf(cur) + 1) % order.length];
    api("/api/v1/player/modes", {
      method: "PUT",
      body: JSON.stringify({ repeat: next }),
    }).catch((e) => showToast(e.message));
  });

  btnStopAfter.addEventListener("click", () => {
    const next = !state.snapshot.player.stop_after_current;
    api("/api/v1/player/modes", {
      method: "PUT",
      body: JSON.stringify({ stop_after_current: next }),
    }).catch((e) => showToast(e.message));
  });

  btnStar.addEventListener("click", () => {
    const song = state.snapshot.player.song;
    if (!song) return;
    const next = !song.starred_at;
    api("/api/v1/star", {
      method: "POST",
      body: JSON.stringify({ kind: "song", id: song.id, starred: next }),
    })
      .then(() => {
        song.starred_at = next ? new Date().toISOString() : "";
        renderNowPlaying();
      })
      .catch((e) => showToast(e.message));
  });

  // Queue controls
  $("btn-queue-clear").addEventListener("click", () => {
    api("/api/v1/queue", { method: "DELETE" }).catch((e) => showToast(e.message));
  });

  $("btn-queue-export").addEventListener("click", async () => {
    try {
      const res = await api("/api/v1/queue/share");
      queueCodeInput.value = res.code || "";
      queueCodePanel.classList.remove("hidden");
      queueCodeInput.select();
      if (navigator.clipboard && res.code) {
        navigator.clipboard.writeText(res.code).then(() => showToast("Queue code copied")).catch(() => {});
      }
    } catch (e) {
      showToast(e.message);
    }
  });

  $("btn-queue-import-open").addEventListener("click", () => {
    queueCodeInput.value = "";
    queueCodePanel.classList.remove("hidden");
    queueCodeInput.focus();
  });

  $("btn-queue-code-close").addEventListener("click", () => {
    queueCodePanel.classList.add("hidden");
  });

  $("btn-queue-import-submit").addEventListener("click", async () => {
    const code = queueCodeInput.value.trim();
    if (!code) return;
    try {
      await api("/api/v1/queue/import", {
        method: "POST",
        body: JSON.stringify({ code, mode: queueImportMode.value }),
      });
      queueCodePanel.classList.add("hidden");
      showToast("Queue imported");
    } catch (e) {
      showToast(e.message);
    }
  });

  // Browse controls
  searchForm.addEventListener("submit", (e) => {
    e.preventDefault();
    state.searchQuery = searchInput.value.trim();
    loadBrowse();
  });

  searchInput.addEventListener("input", () => {
    if (searchInput.value.trim() === "" && state.searchQuery !== "") {
      state.searchQuery = "";
      loadBrowse();
    }
  });

  browseSubtabs.querySelectorAll(".subtab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.browseSubtab = btn.dataset.subtab;
      state.searchQuery = "";
      searchInput.value = "";
      browseSubtabs.querySelectorAll(".subtab-btn").forEach((b) => b.classList.toggle("active", b === btn));
      loadBrowse();
    });
  });

  browseHomeKinds.querySelectorAll("[data-home-kind]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.homeKind = btn.dataset.homeKind;
      browseHomeKinds.querySelectorAll("[data-home-kind]").forEach((b) => b.classList.toggle("active", b === btn));
      loadBrowse();
    });
  });

  // Audio & Timer controls
  speedSlider.addEventListener("input", () => {
    speedLabel.textContent = `${Number(speedSlider.value).toFixed(2)}x`;
  });
  speedSlider.addEventListener("change", () => {
    api("/api/v1/player/speed", {
      method: "PUT",
      body: JSON.stringify({ speed: Number(speedSlider.value) }),
    }).catch((e) => showToast(e.message));
  });

  document.querySelectorAll(".speed-preset").forEach((btn) => {
    btn.addEventListener("click", () => {
      api("/api/v1/player/speed", {
        method: "PUT",
        body: JSON.stringify({ speed: Number(btn.dataset.speed) }),
      }).catch((e) => showToast(e.message));
    });
  });

  document.querySelectorAll(".sleep-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.dataset.sleep;
      if (val === "off") {
        api("/api/v1/sleep-timer", { method: "DELETE" }).catch((e) => showToast(e.message));
      } else if (/^\d+$/.test(val)) {
        api("/api/v1/sleep-timer", {
          method: "POST",
          body: JSON.stringify({ minutes: Number(val) }),
        }).catch((e) => showToast(e.message));
      } else {
        api("/api/v1/sleep-timer", {
          method: "POST",
          body: JSON.stringify({ mode: val }),
        }).catch((e) => showToast(e.message));
      }
    });
  });

  eqToggle.addEventListener("change", () => {
    api("/api/v1/equalizer", {
      method: "PUT",
      body: JSON.stringify({ enabled: eqToggle.checked }),
    }).catch((e) => showToast(e.message));
  });

  eqPreset.addEventListener("change", () => {
    if (!eqPreset.value) return;
    api("/api/v1/equalizer", {
      method: "PUT",
      body: JSON.stringify({ preset_id: eqPreset.value }),
    }).catch((e) => showToast(e.message));
  });

  document.querySelectorAll(".rg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      api("/api/v1/replay-gain", {
        method: "PUT",
        body: JSON.stringify({ mode: btn.dataset.rg }),
      }).catch((e) => showToast(e.message));
    });
  });

  offlineToggle.addEventListener("change", () => {
    api("/api/v1/offline/mode", {
      method: "PUT",
      body: JSON.stringify({ offline: offlineToggle.checked }),
    }).catch((e) => showToast(e.message));
  });

  // Smooth local seek ticker
  setInterval(() => {
    if (state.snapshot.player.playing && !state.isSeeking) {
      renderSeek();
    }
  }, 250);

  renderAll();
  connectWs();
})();
