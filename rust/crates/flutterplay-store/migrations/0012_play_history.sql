-- Schema version 12 of the library cache: the play history (see PlayHistoryStore).
-- One row for each play that counted (the rule of the scrobbles: PlayTracker). The table keeps the newest plays only (a limit in PlayHistoryStore).
-- id: the order of the plays. AUTOINCREMENT keeps a number from coming back after the row is removed.
-- played_at: the time at which the play started, in milliseconds since 1 January 1970.
-- song_id: the id of the song. The other columns are a copy of the fields that the list shows, so that the list does not depend on the library:
-- a song that the server removed stays in the history.
-- title_key, artist_key, album_key: the text of the name for sorting (see sortText()).

CREATE TABLE play_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    played_at INTEGER NOT NULL,
    song_id TEXT NOT NULL,
    title TEXT NOT NULL,
    album_id TEXT NOT NULL,
    album_name TEXT NOT NULL,
    artist_id TEXT NOT NULL,
    artist_name TEXT NOT NULL,
    duration_ms INTEGER NOT NULL,
    year INTEGER NOT NULL,
    cover_art_id TEXT NOT NULL,
    title_key TEXT NOT NULL,
    artist_key TEXT NOT NULL,
    album_key TEXT NOT NULL
);
CREATE INDEX play_history_played_at ON play_history(played_at);
CREATE INDEX play_history_song ON play_history(song_id, id);
