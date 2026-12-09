// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless-safe file-backed implementation of [`flutterplay_platform::SecretStore`].
//!
//! Stores credentials as a JSON map in `<data_dir>/secrets.json` with `0o600`
//! permissions on Unix so the daemon works in containers without D-Bus Secret Service.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use flutterplay_platform::{BoxFuture, SecretError, SecretStore};

/// File-backed credential store for headless environments.
#[derive(Clone, Debug)]
pub struct FileSecretStore {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl FileSecretStore {
    /// Create a secret store backed by `<data_dir>/secrets.json`.
    pub fn new(data_dir: impl AsRef<Path>) -> Self {
        Self {
            path: data_dir.as_ref().join("secrets.json"),
            lock: Arc::new(Mutex::new(())),
        }
    }

    /// Return the path to the backing secrets file.
    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_map(&self) -> Result<BTreeMap<String, String>, SecretError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => {
                if text.trim().is_empty() {
                    return Ok(BTreeMap::new());
                }
                serde_json::from_str(&text)
                    .map_err(|err| SecretError::new(format!("invalid secrets.json: {err}")))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(err) => Err(SecretError::new(format!("cannot read secrets.json: {err}"))),
        }
    }

    fn write_map(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| SecretError::new("secrets path has no parent directory"))?;
        fs::create_dir_all(parent)
            .map_err(|err| SecretError::new(format!("cannot create secrets directory: {err}")))?;

        let json = serde_json::to_string_pretty(map)
            .map_err(|err| SecretError::new(format!("cannot serialize secrets: {err}")))?;

        let tmp_path = parent.join(format!(".secrets.json.tmp.{}", std::process::id()));
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }

        let mut file = opts
            .open(&tmp_path)
            .map_err(|err| SecretError::new(format!("cannot open temp secrets file: {err}")))?;
        file.write_all(json.as_bytes())
            .and_then(|()| file.write_all(b"\n"))
            .and_then(|()| file.sync_all())
            .map_err(|err| {
                let _ = fs::remove_file(&tmp_path);
                SecretError::new(format!("cannot write temp secrets file: {err}"))
            })?;
        drop(file);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
        }

        fs::rename(&tmp_path, &self.path).map_err(|err| {
            let _ = fs::remove_file(&tmp_path);
            SecretError::new(format!("cannot replace secrets.json: {err}"))
        })?;

        Ok(())
    }
}

impl SecretStore for FileSecretStore {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let store = self.clone();
        let key = key.to_owned();
        Box::pin(async move {
            let _guard = store
                .lock
                .lock()
                .map_err(|_| SecretError::new("secret store lock poisoned"))?;
            let map = store.read_map()?;
            Ok(map.get(&key).cloned())
        })
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        let store = self.clone();
        let key = key.to_owned();
        let secret = secret.to_owned();
        Box::pin(async move {
            let _guard = store
                .lock
                .lock()
                .map_err(|_| SecretError::new("secret store lock poisoned"))?;
            let mut map = store.read_map()?;
            map.insert(key, secret);
            store.write_map(&map)
        })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        let store = self.clone();
        let key = key.to_owned();
        Box::pin(async move {
            let _guard = store
                .lock
                .lock()
                .map_err(|_| SecretError::new("secret store lock poisoned"))?;
            if !store.path.exists() {
                return Ok(());
            }
            let mut map = store.read_map()?;
            if map.remove(&key).is_some() {
                store.write_map(&map)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn roundtrip_put_get_delete() {
        let dir = TempDir::new().unwrap();
        let store = FileSecretStore::new(dir.path());

        assert_eq!(store.get("profile-1").await.unwrap(), None);

        store.put("profile-1", "s3cr3t").await.unwrap();
        store.put("profile-2", "another").await.unwrap();

        assert_eq!(
            store.get("profile-1").await.unwrap().as_deref(),
            Some("s3cr3t")
        );
        assert_eq!(
            store.get("profile-2").await.unwrap().as_deref(),
            Some("another")
        );

        // Overwrite existing key.
        store.put("profile-1", "updated").await.unwrap();
        assert_eq!(
            store.get("profile-1").await.unwrap().as_deref(),
            Some("updated")
        );

        // Delete existing key and non-existent key.
        store.delete("profile-1").await.unwrap();
        store.delete("missing").await.unwrap();
        assert_eq!(store.get("profile-1").await.unwrap(), None);
        assert_eq!(
            store.get("profile-2").await.unwrap().as_deref(),
            Some("another")
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_permissions_are_0600() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let store = FileSecretStore::new(dir.path());
        store.put("k", "v").await.unwrap();

        let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
