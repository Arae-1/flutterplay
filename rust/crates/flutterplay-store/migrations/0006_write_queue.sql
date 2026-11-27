-- Schema version 6 of the library cache: the queue of the writes that wait for the server (see WriteQueue).
-- A row is one write that the user made while the server could not be reached.
-- id: the order of the writes. AUTOINCREMENT keeps an id from coming back after the row is removed.
-- kind: 0 scrobble, 1 star, 2 unstar, 3 rating, 4 play queue.
-- key: the identity of the target of the row. A newer row with the same kind and key replaces an older one (see WriteQueueStore).
-- payload: the arguments of the call as JSON text.
-- created_at: milliseconds since 1 January 1970.
-- attempts: the number of answers of the server that refused the row.
-- last_error: a short code of the last failure (for example "network" or "server:70"). Empty when there is none.

CREATE TABLE write_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind INTEGER NOT NULL CHECK (kind IN (0, 1, 2, 3, 4)),
    key TEXT NOT NULL,
    payload TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error TEXT NOT NULL DEFAULT ''
);
CREATE INDEX write_queue_key ON write_queue(kind, key);
