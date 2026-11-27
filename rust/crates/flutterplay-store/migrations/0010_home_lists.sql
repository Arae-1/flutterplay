-- Schema version 10 of the library cache: the album lists of the Home page (see HomeListStore).
-- The server gives these lists (getAlbumList2 with the types recent, frequent, newest, and random). The cache keeps the last answer of each type,
-- so that the page can show it again, also in offline mode.
-- home_list: one row for each album of a list. kind: the type of the list. position: the place in the list, from 0.
-- The other columns are the fields of the album record that a tile shows.
-- home_list_state: the time at which the server gave the list, in milliseconds since 1 January 1970.
-- A list with no album has a row here and no row in home_list.

CREATE TABLE home_list (
    kind TEXT NOT NULL,
    position INTEGER NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    artist_id TEXT NOT NULL,
    artist_name TEXT NOT NULL,
    year INTEGER NOT NULL,
    genre TEXT NOT NULL,
    song_count INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    cover_art_id TEXT NOT NULL,
    starred_at TEXT NOT NULL,
    rating INTEGER NOT NULL,
    PRIMARY KEY (kind, position)
);

CREATE TABLE home_list_state (
    kind TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL
);
