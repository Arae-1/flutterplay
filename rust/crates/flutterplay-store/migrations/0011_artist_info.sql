-- Schema version 11 of the library cache: the information about an artist that the server gave (see ArtistInfoStore).
-- The server gives it with getArtistInfo2. The application asks only when the user turned on "Show artist info".
-- artist_id: the id of the artist. One row for each artist that the application asked about.
-- biography: the biography as plain text. last_fm_url and musicbrainz_id: the links of the artist. Each column is empty when the server gave no value.
-- similar_ids: the ids of the similar artists, in the order of the server, as a JSON array of text.
-- fetched_at: the time at which the server gave the information, in milliseconds since 1 January 1970.

CREATE TABLE artist_info (
    artist_id TEXT PRIMARY KEY,
    biography TEXT NOT NULL,
    last_fm_url TEXT NOT NULL,
    musicbrainz_id TEXT NOT NULL,
    similar_ids TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
