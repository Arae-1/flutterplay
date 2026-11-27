-- Schema version 1 of the library cache.
-- The columns named sort_key hold a case-folded text for sorting.
-- The columns named seen hold the number of the last sync that has seen the row.

CREATE TABLE artist (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    sort_name TEXT NOT NULL,
    sort_key TEXT NOT NULL,
    album_count INTEGER NOT NULL,
    cover_art_id TEXT NOT NULL,
    starred_at TEXT NOT NULL,
    rating INTEGER NOT NULL,
    seen INTEGER NOT NULL
);
CREATE INDEX artist_sort ON artist(sort_key, id);

CREATE TABLE album (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    sort_name TEXT NOT NULL,
    sort_key TEXT NOT NULL,
    artist_id TEXT NOT NULL,
    artist_name TEXT NOT NULL,
    year INTEGER NOT NULL,
    genre TEXT NOT NULL,
    song_count INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    cover_art_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    starred_at TEXT NOT NULL,
    rating INTEGER NOT NULL,
    seen INTEGER NOT NULL
);
CREATE INDEX album_sort ON album(sort_key, id);
CREATE INDEX album_artist ON album(artist_id, year);
CREATE INDEX album_genre ON album(genre, sort_key);
CREATE INDEX album_created ON album(created_at);

CREATE TABLE song (
    id TEXT PRIMARY KEY,
    album_id TEXT NOT NULL,
    album_name TEXT NOT NULL,
    artist_id TEXT NOT NULL,
    artist_name TEXT NOT NULL,
    title TEXT NOT NULL,
    sort_key TEXT NOT NULL,
    track_no INTEGER NOT NULL,
    disc_no INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    year INTEGER NOT NULL,
    genre TEXT NOT NULL,
    suffix TEXT NOT NULL,
    bitrate INTEGER NOT NULL,
    size INTEGER NOT NULL,
    path TEXT NOT NULL,
    cover_art_id TEXT NOT NULL,
    starred_at TEXT NOT NULL,
    rating INTEGER NOT NULL,
    play_count INTEGER NOT NULL,
    rg_track_gain REAL,
    rg_album_gain REAL,
    rg_track_peak REAL,
    rg_album_peak REAL,
    seen INTEGER NOT NULL
);
CREATE INDEX song_sort ON song(sort_key, id);
CREATE INDEX song_album ON song(album_id, disc_no, track_no);
CREATE INDEX song_artist ON song(artist_id, sort_key);
CREATE INDEX song_genre ON song(genre, sort_key);

CREATE TABLE genre (
    name TEXT PRIMARY KEY,
    sort_key TEXT NOT NULL,
    song_count INTEGER NOT NULL,
    album_count INTEGER NOT NULL
);

CREATE TABLE playlist (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    sort_key TEXT NOT NULL,
    owner TEXT NOT NULL,
    public INTEGER NOT NULL,
    song_count INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    updated_at TEXT NOT NULL,
    cover_art_id TEXT NOT NULL
);

CREATE TABLE playlist_song (
    playlist_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    song_id TEXT NOT NULL,
    PRIMARY KEY (playlist_id, position)
);

CREATE TABLE sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
