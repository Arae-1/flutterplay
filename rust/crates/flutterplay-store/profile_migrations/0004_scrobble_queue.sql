-- Schema version 4 of the application database: the plays that wait for the server (the scrobble queue).
-- A row is one play of one song for one server profile. The column id gives the order of the plays.
-- AUTOINCREMENT keeps an id from coming back after the row is removed.
-- played_at is the time at which the play started, in milliseconds since 1 January 1970.

CREATE TABLE scrobble (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id TEXT NOT NULL,
    song_id TEXT NOT NULL,
    played_at INTEGER NOT NULL
);
CREATE INDEX scrobble_profile ON scrobble(profile_id, id);
