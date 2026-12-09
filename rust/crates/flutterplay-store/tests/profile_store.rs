// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::Path;

use flutterplay_store::{PROFILE_MIGRATIONS, ProfileStore, apply_migrations};
use flutterplay_types::ServerProfile;
use rusqlite::Connection;
use tempfile::TempDir;

fn write_old_database(path: &Path, statements: &[&str]) {
    let conn = Connection::open(path).expect("open old db");
    for statement in statements {
        conn.execute(statement, []).expect("execute old statement");
    }
}

fn schema_one_statement() -> &'static str {
    "CREATE TABLE profile (id TEXT PRIMARY KEY, base_url TEXT NOT NULL, user_name TEXT NOT NULL)"
}

fn scalar_i64(path: &Path, sql: &str) -> i64 {
    let conn = Connection::open(path).expect("open db");
    conn.query_row(sql, [], |row| row.get(0))
        .expect("query scalar")
}

#[test]
fn starts_empty() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open in memory");
    assert!(store.profiles().expect("profiles").is_empty());
}

#[test]
fn save_assigns_an_id() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut profile = ServerProfile::new("https://music.example.org/navidrome", "ann");
    assert!(profile.id.is_empty());
    store.save(&mut profile).expect("save");
    assert!(!profile.id.is_empty());

    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, profile.id);
    assert_eq!(profiles[0].base_url, profile.base_url);
    assert_eq!(profiles[0].user_name, "ann");
}

#[test]
fn save_with_an_id_updates() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut profile = ServerProfile::new("http://192.0.2.5:4533", "ann");
    store.save(&mut profile).expect("save");
    profile.user_name = "bob".to_owned();
    store.save(&mut profile).expect("update");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].user_name, "bob");
}

#[test]
fn remove_deletes() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut first = ServerProfile::new("https://a.example.org", "ann");
    let mut second = ServerProfile::new("https://b.example.org", "bob");
    store.save(&mut first).expect("save first");
    store.save(&mut second).expect("save second");
    store.remove(&first.id).expect("remove first");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, second.id);
}

#[test]
fn profiles_survive_reopen() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    let id = {
        let mut store = ProfileStore::new();
        store.open(&path).expect("open");
        let mut profile = ServerProfile::new("https://a.example.org", "ann");
        store.save(&mut profile).expect("save");
        profile.id
    };
    let mut store = ProfileStore::new();
    store.open(&path).expect("reopen");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, id);
}

#[test]
fn plain_http_confirmation_is_stored() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    {
        let mut store = ProfileStore::new();
        store.open(&path).expect("open");
        let mut profile = ServerProfile::new("http://192.0.2.5:4533", "ann");
        store.save(&mut profile).expect("save");
        assert!(store.profiles().expect("profiles")[0].needs_plain_http_confirmation());
        profile.confirm_plain_http();
        store.save(&mut profile).expect("save confirmed");
    }
    let mut store = ProfileStore::new();
    store.open(&path).expect("reopen");
    assert!(!store.profiles().expect("profiles")[0].needs_plain_http_confirmation());
}

#[test]
fn changed_address_resets_stored_confirmation() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut profile = ServerProfile::new("http://192.0.2.5:4533", "ann");
    profile.confirm_plain_http();
    store.save(&mut profile).expect("save");
    profile.base_url = "http://192.0.2.6:4533".to_owned();
    store.save(&mut profile).expect("save updated");
    assert!(store.profiles().expect("profiles")[0].needs_plain_http_confirmation());
}

#[test]
fn name_is_stored() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    {
        let mut store = ProfileStore::new();
        store.open(&path).expect("open");
        let mut profile = ServerProfile::new("https://a.example.org", "ann");
        profile.name = "Home server".to_owned();
        store.save(&mut profile).expect("save");
        profile.name = "Office".to_owned();
        store.save(&mut profile).expect("update");
    }
    let mut store = ProfileStore::new();
    store.open(&path).expect("reopen");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].name, "Office");
}

#[test]
fn profile_without_name_has_an_empty_name() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut profile = ServerProfile::new("https://a.example.org", "ann");
    store.save(&mut profile).expect("save");
    assert!(store.profiles().expect("profiles")[0].name.is_empty());
}

#[test]
fn upgrade_from_schema_one_keeps_the_profile() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    write_old_database(
        &path,
        &[
            schema_one_statement(),
            "INSERT INTO profile VALUES('id-1', 'http://192.0.2.5:4533', 'ann')",
            "PRAGMA user_version = 1",
        ],
    );

    let mut store = ProfileStore::new();
    store.open(&path).expect("open upgraded");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, "id-1");
    assert_eq!(profiles[0].base_url, "http://192.0.2.5:4533");
    assert_eq!(profiles[0].user_name, "ann");
    assert!(profiles[0].needs_plain_http_confirmation());
    assert!(profiles[0].name.is_empty());

    let mut second = ServerProfile::new("https://b.example.org", "bob");
    second.name = "Second".to_owned();
    store.save(&mut second).expect("save second");
    assert_eq!(store.profiles().expect("profiles").len(), 2);
}

#[test]
fn upgrade_from_schema_two_keeps_the_confirmation() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    write_old_database(
        &path,
        &[
            schema_one_statement(),
            "ALTER TABLE profile ADD COLUMN plain_http_confirmed_url TEXT",
            "INSERT INTO profile VALUES('id-1', 'http://192.0.2.5:4533', 'ann', 'http://192.0.2.5:4533')",
            "PRAGMA user_version = 2",
        ],
    );

    let mut store = ProfileStore::new();
    store.open(&path).expect("open upgraded");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 1);
    assert!(!profiles[0].needs_plain_http_confirmation());
    assert!(profiles[0].name.is_empty());
}

#[test]
fn upgrade_from_schema_three_adds_the_scrobble_queue() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    write_old_database(
        &path,
        &[
            schema_one_statement(),
            "ALTER TABLE profile ADD COLUMN plain_http_confirmed_url TEXT",
            "ALTER TABLE profile ADD COLUMN name TEXT",
            "INSERT INTO profile VALUES('id-1', 'https://a.example.org', 'ann', NULL, 'Home')",
            "PRAGMA user_version = 3",
        ],
    );

    {
        let mut store = ProfileStore::new();
        store.open(&path).expect("open upgraded");
        let profiles = store.profiles().expect("profiles");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Home");
    }
    assert_eq!(
        scalar_i64(&path, "PRAGMA user_version"),
        PROFILE_MIGRATIONS.len() as i64
    );
    assert_eq!(scalar_i64(&path, "SELECT COUNT(*) FROM scrobble"), 0);
    {
        let mut store = ProfileStore::new();
        store.open(&path).expect("reopen");
    }
    assert_eq!(
        scalar_i64(&path, "PRAGMA user_version"),
        PROFILE_MIGRATIONS.len() as i64
    );
}

#[test]
fn database_of_a_newer_program_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    write_old_database(&path, &[schema_one_statement(), "PRAGMA user_version = 99"]);
    let mut store = ProfileStore::new();
    assert!(store.open(&path).is_err());
    assert!(!store.last_error().is_empty());
}

#[test]
fn database_table_has_no_password_column() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    let mut store = ProfileStore::new();
    store.open(&path).expect("open");
    let mut profile = ServerProfile::new("https://a.example.org", "ann");
    store.save(&mut profile).expect("save");
    store.close();

    let content = fs::read(&path).expect("read sqlite file");
    assert!(!content.windows(b"password".len()).any(|w| w == b"password"));
}

#[test]
fn migrates_from_every_prior_version_0_to_newest() {
    let newest = PROFILE_MIGRATIONS.len();
    assert_eq!(newest, 6);
    for version in 0..=newest {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join(format!("app-v{version}.sqlite"));
        {
            let mut conn = Connection::open(&path).expect("create old db");
            apply_migrations(&mut conn, &PROFILE_MIGRATIONS[..version])
                .expect("apply partial migrations");
            if version >= 1 {
                conn.execute(
                    "INSERT INTO profile(id, base_url, user_name) VALUES('p1', 'https://a.example.org', 'ann')",
                    [],
                )
                .expect("insert v1 profile");
            }
        }
        assert_eq!(scalar_i64(&path, "PRAGMA user_version"), version as i64);

        let mut store = ProfileStore::new();
        store.open(&path).expect("migrate to newest");
        store.close();

        assert_eq!(scalar_i64(&path, "PRAGMA user_version"), newest as i64);
        assert_eq!(scalar_i64(&path, "SELECT COUNT(*) FROM scrobble"), 0);

        let mut reopened = ProfileStore::new();
        reopened.open(&path).expect("reopen migrated");
        let profiles = reopened.profiles().expect("profiles");
        if version >= 1 {
            assert_eq!(profiles.len(), 1);
            assert_eq!(profiles[0].id, "p1");
        } else {
            assert!(profiles.is_empty());
        }
    }
}

#[test]
fn profiles_returns_most_recently_saved_first() {
    let mut store = ProfileStore::new();
    store.open_in_memory().expect("open");
    let mut first = ServerProfile::new("https://a.example.org", "ann");
    let mut second = ServerProfile::new("https://b.example.org", "bob");
    store.save(&mut first).expect("save first");
    store.save(&mut second).expect("save second");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles[0].id, second.id);
    assert_eq!(profiles[1].id, first.id);

    // Re-saving first makes it the active/most-recent profile again.
    store.save(&mut first).expect("resave first");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles[0].id, first.id);
    assert_eq!(profiles[1].id, second.id);
}
