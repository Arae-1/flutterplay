CREATE TABLE scrobble_account (
    id TEXT PRIMARY KEY,
    base_url TEXT NOT NULL,
    user_name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX scrobble_account_base_url ON scrobble_account(base_url, created_at);
