// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite schema migrations that use `PRAGMA user_version`.

use std::path::Path;

use rusqlite::Connection;

use crate::error::{StoreError, StoreResult};

/// Ordered SQL migrations for the library cache database.
pub const LIBRARY_MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_genre_nocase_indexes.sql"),
    include_str!("../migrations/0003_offline_cache.sql"),
    include_str!("../migrations/0004_song_updated_at.sql"),
    include_str!("../migrations/0005_offline_part_validator.sql"),
    include_str!("../migrations/0006_write_queue.sql"),
    include_str!("../migrations/0007_play_queue_copy.sql"),
    include_str!("../migrations/0008_write_queue_sending.sql"),
    include_str!("../migrations/0009_sort_keys.sql"),
    include_str!("../migrations/0010_home_lists.sql"),
    include_str!("../migrations/0011_artist_info.sql"),
    include_str!("../migrations/0012_play_history.sql"),
    include_str!("../migrations/0013_artist_info_metadata.sql"),
    include_str!("../migrations/0014_smart_playlists.sql"),
];

/// Ordered SQL migrations for the application database (`app.sqlite`).
pub const PROFILE_MIGRATIONS: &[&str] = &[
    include_str!("../profile_migrations/0001_initial.sql"),
    include_str!("../profile_migrations/0002_plain_http_confirmation.sql"),
    include_str!("../profile_migrations/0003_profile_name.sql"),
    include_str!("../profile_migrations/0004_scrobble_queue.sql"),
    include_str!("../profile_migrations/0005_profile_last_used.sql"),
    include_str!("../profile_migrations/0006_scrobble_accounts.sql"),
];

/// Drop the lines whose trimmed text starts with `--`. Split on `;`. Drop the empty items.
pub fn statements_of(script: &str) -> Vec<String> {
    let lines: Vec<&str> = script
        .split('\n')
        .filter(|line| !line.trim().starts_with("--"))
        .collect();
    lines
        .join("\n")
        .split(';')
        .filter(|statement| !statement.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// Bring the schema of an open SQLite database to the newest version.
/// Return an error when a migration fails or when the database is newer than the migration list.
pub fn apply_migrations(conn: &mut Connection, migrations: &[&str]) -> StoreResult<()> {
    let current_version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current_version < 0 || current_version as usize > migrations.len() {
        return Err(StoreError::NewerSchemaVersion {
            current: current_version,
            known: migrations.len(),
        });
    }

    for (index, script) in migrations.iter().enumerate().skip(current_version as usize) {
        let statements = statements_of(script);
        let tx = conn.transaction()?;
        for statement in &statements {
            tx.execute(statement, [])?;
        }
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// Open or create a SQLite database. Enable WAL mode and `synchronous = NORMAL`. Run the migrations.
/// Pass `":memory:"` to open a database in memory.
pub fn open_sqlite(path: impl AsRef<Path>, migrations: &[&str]) -> StoreResult<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "cache_size", -512)?;
    conn.pragma_update(None, "mmap_size", 0)?;
    conn.pragma_update(None, "temp_store", "FILE")?;
    apply_migrations(&mut conn, migrations)?;
    Ok(conn)
}
