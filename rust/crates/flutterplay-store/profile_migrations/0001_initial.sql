-- Schema version 1 of the application database (server profiles).

CREATE TABLE profile (
    id TEXT PRIMARY KEY,
    base_url TEXT NOT NULL,
    user_name TEXT NOT NULL
);
