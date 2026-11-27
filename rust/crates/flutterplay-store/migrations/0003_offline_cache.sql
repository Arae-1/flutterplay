-- Schema version 3 of the library cache: the offline cache.
-- The tables are local state. A sync of the library never changes them.
--
-- offline_pin: an item that the user pinned. The columns name and cover_art_id keep what the screen needs when the library row is gone.
-- offline_pin_member: the songs that a pin needs. A song pin has one member, the song itself.
--   A song is needed when one member row names it.
-- offline_file: one row for each song that was ever needed and whose file is not removed yet.
--   state: 0 queued, 1 downloading, 2 ready, 3 failed.
--   remote: 0 current, 1 changed on the server, 2 missing on the server.
--   path: relative to the folder of the profile. Empty until a complete file is on the disk.
--   quality: the key text of the quality of the file (see OfflineQuality).
--   server_size, server_suffix, server_marker: what the song had on the server when the file was made.
-- offline_lyrics: the lyrics of a needed song. found = 0 means that the lookup found no lyrics.

CREATE TABLE offline_pin (
    kind INTEGER NOT NULL CHECK (kind IN (0, 1, 2)),
    item_id TEXT NOT NULL,
    name TEXT NOT NULL,
    cover_art_id TEXT NOT NULL,
    pinned_at INTEGER NOT NULL,
    PRIMARY KEY (kind, item_id)
);

CREATE TABLE offline_pin_member (
    kind INTEGER NOT NULL,
    item_id TEXT NOT NULL,
    song_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    PRIMARY KEY (kind, item_id, song_id)
);
CREATE INDEX offline_pin_member_song ON offline_pin_member(song_id);

CREATE TABLE offline_file (
    song_id TEXT PRIMARY KEY,
    state INTEGER NOT NULL CHECK (state IN (0, 1, 2, 3)),
    remote INTEGER NOT NULL CHECK (remote IN (0, 1, 2)),
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    suffix TEXT NOT NULL,
    content_type TEXT NOT NULL,
    quality TEXT NOT NULL,
    server_size INTEGER NOT NULL,
    server_suffix TEXT NOT NULL,
    server_marker TEXT NOT NULL,
    bytes_done INTEGER NOT NULL,
    requested_at INTEGER NOT NULL,
    finished_at INTEGER NOT NULL,
    error TEXT NOT NULL
);
CREATE INDEX offline_file_state ON offline_file(state, requested_at);

CREATE TABLE offline_lyrics (
    song_id TEXT PRIMARY KEY,
    found INTEGER NOT NULL,
    source TEXT NOT NULL,
    synced INTEGER NOT NULL,
    language TEXT NOT NULL,
    lines TEXT NOT NULL
);
