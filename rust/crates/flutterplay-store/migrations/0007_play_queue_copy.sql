-- Schema version 7 of the library cache: the local copy of the play queue (see PlayQueueCopyStore).
-- The library cache is one file for each server profile, so the table needs no profile column. It holds one row at most.
-- song_ids: the song ids in the order of the queue, as a JSON array of text.
-- current_index: the index of the current song, or -1 when the queue is empty.
-- position_ms: the position in the current song, in milliseconds.
-- saved_at: milliseconds since 1 January 1970.

CREATE TABLE play_queue_copy (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    song_ids TEXT NOT NULL,
    current_index INTEGER NOT NULL,
    position_ms INTEGER NOT NULL,
    saved_at INTEGER NOT NULL
);
