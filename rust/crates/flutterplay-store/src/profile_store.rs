// SPDX-License-Identifier: GPL-3.0-or-later
//! Server profiles in the application database (`app.sqlite`).

use std::path::Path;

use flutterplay_types::ServerProfile;
use rusqlite::{Connection, params};

use crate::error::{StoreError, StoreResult};
use crate::migrations::{PROFILE_MIGRATIONS, open_sqlite};

fn new_uuid_v4() -> StoreResult<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|err| StoreError::Random(err.to_string()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    ))
}

/// An additional scrobble account linked to a server base URL.
/// Passwords stay in the credential store under `scrobble:<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrobbleAccount {
    pub id: String,
    pub base_url: String,
    pub user_name: String,
    pub enabled: bool,
}

fn read_scrobble_account(row: &rusqlite::Row<'_>) -> rusqlite::Result<ScrobbleAccount> {
    let id: Option<String> = row.get(0)?;
    let base_url: Option<String> = row.get(1)?;
    let user_name: Option<String> = row.get(2)?;
    let enabled: i64 = row.get(3)?;
    Ok(ScrobbleAccount {
        id: id.unwrap_or_default(),
        base_url: base_url.unwrap_or_default(),
        user_name: user_name.unwrap_or_default(),
        enabled: enabled != 0,
    })
}

/// Server profiles in the application database (`app.sqlite`).
/// Passwords stay in the credential store under the profile id.
/// This type is not thread safe. Use it on one thread only.
#[derive(Debug, Default)]
pub struct ProfileStore {
    conn: Option<Connection>,
    last_error: String,
}

impl ProfileStore {
    /// Create a closed profile store.
    pub fn new() -> Self {
        Self::default()
    }

    fn conn(&self) -> StoreResult<&Connection> {
        self.conn.as_ref().ok_or(StoreError::NotOpen)
    }

    fn conn_mut(&mut self) -> StoreResult<&mut Connection> {
        self.conn.as_mut().ok_or(StoreError::NotOpen)
    }

    fn fail<T>(&mut self, err: StoreError) -> StoreResult<T> {
        self.last_error = err.to_string();
        Err(err)
    }

    /// Open or create the database file and apply migrations.
    /// Pass `":memory:"` to open a database in memory.
    pub fn open(&mut self, path: impl AsRef<Path>) -> StoreResult<()> {
        self.close();
        self.last_error.clear();
        match open_sqlite(path, PROFILE_MIGRATIONS) {
            Ok(conn) => {
                self.conn = Some(conn);
                Ok(())
            }
            Err(err) => {
                self.last_error = err.to_string();
                Err(err)
            }
        }
    }

    /// Open a new in-memory database and apply migrations.
    pub fn open_in_memory(&mut self) -> StoreResult<()> {
        self.open(":memory:")
    }

    /// Close the database connection when open.
    pub fn close(&mut self) {
        self.conn = None;
    }

    /// Return the text of the last error, or an empty string when the last operation worked.
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    /// Return all stored server profiles, most recently used first.
    pub fn profiles(&self) -> StoreResult<Vec<ServerProfile>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, base_url, user_name, plain_http_confirmed_url, name FROM profile ORDER BY last_used_at DESC, rowid ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: Option<String> = row.get(0)?;
            let base_url: Option<String> = row.get(1)?;
            let user_name: Option<String> = row.get(2)?;
            let confirmed: Option<String> = row.get(3)?;
            let name: Option<String> = row.get(4)?;
            Ok(ServerProfile {
                base_url: base_url.unwrap_or_default(),
                user_name: user_name.unwrap_or_default(),
                id: id.unwrap_or_default(),
                plain_http_confirmed_url: confirmed.unwrap_or_default(),
                name: name.unwrap_or_default(),
            })
        })?;

        let mut result = Vec::new();
        for item in rows {
            result.push(item?);
        }
        Ok(result)
    }

    /// Insert the profile, or update it when its id is stored.
    /// A profile without an id gets a new UUID.
    pub fn save(&mut self, profile: &mut ServerProfile) -> StoreResult<()> {
        if profile.id.is_empty() {
            profile.id = match new_uuid_v4() {
                Ok(id) => id,
                Err(err) => return self.fail(err),
            };
        }
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "INSERT INTO profile(id, base_url, user_name, plain_http_confirmed_url, name, last_used_at) \
                 VALUES(?1, ?2, ?3, ?4, ?5, COALESCE((SELECT MAX(last_used_at) FROM profile), 0) + 1) \
                 ON CONFLICT(id) DO UPDATE SET base_url = excluded.base_url, user_name = excluded.user_name, \
                 plain_http_confirmed_url = excluded.plain_http_confirmed_url, name = excluded.name, \
                 last_used_at = excluded.last_used_at",
                params![
                    profile.id,
                    profile.base_url,
                    profile.user_name,
                    profile.plain_http_confirmed_url,
                    profile.name,
                ],
            )
            .map(|_| ())
            .map_err(StoreError::from)
        };
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }

    /// Remove a profile and its pending scrobbles in one transaction.
    pub fn remove(&mut self, id: &str) -> StoreResult<()> {
        let result = (|| -> StoreResult<()> {
            let conn = self.conn_mut()?;
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM scrobble WHERE profile_id = ?1", [id])?;
            tx.execute("DELETE FROM profile WHERE id = ?1", [id])?;
            tx.commit()?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }

    /// Return all stored extra scrobble accounts in creation order.
    pub fn scrobble_accounts(&self) -> StoreResult<Vec<ScrobbleAccount>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, base_url, user_name, enabled FROM scrobble_account ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map([], read_scrobble_account)?;
        let mut result = Vec::new();
        for item in rows {
            result.push(item?);
        }
        Ok(result)
    }

    /// Return stored extra scrobble accounts matching `base_url`, in creation order.
    pub fn scrobble_accounts_for_url(&self, base_url: &str) -> StoreResult<Vec<ScrobbleAccount>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, base_url, user_name, enabled FROM scrobble_account WHERE base_url = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map([base_url], read_scrobble_account)?;
        let mut result = Vec::new();
        for item in rows {
            result.push(item?);
        }
        Ok(result)
    }

    /// Insert an extra scrobble account, or update it when its id is stored.
    /// An account without an id gets a new UUID v4.
    pub fn save_scrobble_account(&mut self, account: &mut ScrobbleAccount) -> StoreResult<()> {
        if account.id.is_empty() {
            account.id = match new_uuid_v4() {
                Ok(id) => id,
                Err(err) => return self.fail(err),
            };
        }
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "INSERT INTO scrobble_account(id, base_url, user_name, enabled, created_at) \
                 VALUES(?1, ?2, ?3, ?4, COALESCE((SELECT MAX(created_at) FROM scrobble_account), 0) + 1) \
                 ON CONFLICT(id) DO UPDATE SET base_url = excluded.base_url, user_name = excluded.user_name, \
                 enabled = excluded.enabled",
                params![
                    account.id,
                    account.base_url,
                    account.user_name,
                    if account.enabled { 1i64 } else { 0i64 },
                ],
            )
            .map(|_| ())
            .map_err(StoreError::from)
        };
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }

    /// Enable or disable a stored extra scrobble account.
    pub fn set_scrobble_account_enabled(&mut self, id: &str, enabled: bool) -> StoreResult<()> {
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute(
                "UPDATE scrobble_account SET enabled = ?2 WHERE id = ?1",
                params![id, if enabled { 1i64 } else { 0i64 }],
            )
            .map(|_| ())
            .map_err(StoreError::from)
        };
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }

    /// Remove an extra scrobble account by id.
    pub fn remove_scrobble_account(&mut self, id: &str) -> StoreResult<()> {
        let result = {
            let conn = match self.conn() {
                Ok(conn) => conn,
                Err(err) => return self.fail(err),
            };
            conn.execute("DELETE FROM scrobble_account WHERE id = ?1", [id])
                .map(|_| ())
                .map_err(StoreError::from)
        };
        match result {
            Ok(()) => {
                self.last_error.clear();
                Ok(())
            }
            Err(err) => self.fail(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrobble_accounts_crud() {
        let mut store = ProfileStore::new();
        store.open_in_memory().unwrap();

        let mut first = ScrobbleAccount {
            id: String::new(),
            base_url: "https://music.example".to_owned(),
            user_name: "alice".to_owned(),
            enabled: true,
        };
        store.save_scrobble_account(&mut first).unwrap();
        assert!(!first.id.is_empty());

        let mut second = ScrobbleAccount {
            id: String::new(),
            base_url: "https://other.example".to_owned(),
            user_name: "bob".to_owned(),
            enabled: false,
        };
        store.save_scrobble_account(&mut second).unwrap();
        assert_ne!(first.id, second.id);

        let all = store.scrobble_accounts().unwrap();
        assert_eq!(all, vec![first.clone(), second.clone()]);

        let filtered = store
            .scrobble_accounts_for_url("https://music.example")
            .unwrap();
        assert_eq!(filtered, vec![first.clone()]);

        // Upsert existing id.
        first.user_name = "alice2".to_owned();
        store.save_scrobble_account(&mut first).unwrap();
        let filtered = store
            .scrobble_accounts_for_url("https://music.example")
            .unwrap();
        assert_eq!(filtered, vec![first.clone()]);

        // Toggle enabled.
        store
            .set_scrobble_account_enabled(&first.id, false)
            .unwrap();
        let updated = store
            .scrobble_accounts_for_url("https://music.example")
            .unwrap();
        assert!(!updated[0].enabled);

        // Remove.
        store.remove_scrobble_account(&first.id).unwrap();
        let remaining = store.scrobble_accounts().unwrap();
        assert_eq!(remaining, vec![second]);
    }
}
