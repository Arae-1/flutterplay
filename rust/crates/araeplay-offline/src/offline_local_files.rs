// SPDX-License-Identifier: GPL-3.0-or-later
//! In-memory index of playable local offline song and cover paths.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use crate::offline_storage::OfflineStorage;

type ChangedListener = Arc<dyn Fn(Vec<String>) + Send + Sync>;

struct Inner {
    storage: OfflineStorage,
    relative: HashMap<String, String>,
    paths: HashMap<String, String>,
    listener: Option<ChangedListener>,
}

/// In-memory index mapping each downloaded song id to its absolute local file path.
///
/// Queries read only from memory and never touch SQLite or the filesystem.
pub struct OfflineLocalFiles {
    inner: Mutex<Inner>,
}

impl Default for OfflineLocalFiles {
    fn default() -> Self {
        Self::new()
    }
}

impl OfflineLocalFiles {
    /// Create an empty index with no storage directory.
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                storage: OfflineStorage::new("", ""),
                relative: HashMap::new(),
                paths: HashMap::new(),
                listener: None,
            }),
        }
    }

    /// Set the listener invoked with changed song ids when paths change.
    pub fn set_listener(&self, listener: Option<ChangedListener>) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = listener;
    }

    fn rebuild(inner: &mut Inner) -> Vec<String> {
        let has_storage = inner.storage.is_valid() && !inner.storage.root().is_empty();
        let mut paths = HashMap::new();
        if has_storage {
            for (song_id, rel) in &inner.relative {
                let abs = inner.storage.absolute_path(rel);
                if !abs.is_empty() {
                    paths.insert(song_id.clone(), abs);
                }
            }
        }
        let mut ids = BTreeSet::new();
        for (song_id, abs) in &paths {
            if inner.paths.get(song_id) != Some(abs) {
                ids.insert(song_id.clone());
            }
        }
        for song_id in inner.paths.keys() {
            if !paths.contains_key(song_id) {
                ids.insert(song_id.clone());
            }
        }
        inner.paths = paths;
        ids.into_iter().collect()
    }

    fn emit(&self, listener: Option<ChangedListener>, ids: Vec<String>) {
        if !ids.is_empty()
            && let Some(cb) = listener
        {
            cb(ids);
        }
    }

    /// Set the storage root and profile id, recomputing absolute paths.
    pub fn set_storage(&self, root: &str, profile_id: &str) {
        let (listener, ids) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.storage = OfflineStorage::new(root, profile_id);
            let ids = Self::rebuild(&mut inner);
            (inner.listener.clone(), ids)
        };
        self.emit(listener, ids);
    }

    /// Replace the map of relative song paths and notify listeners for changed entries.
    pub fn set_files(&self, relative_paths: HashMap<String, String>) {
        let (listener, ids) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.relative = relative_paths;
            let ids = Self::rebuild(&mut inner);
            (inner.listener.clone(), ids)
        };
        self.emit(listener, ids);
    }

    /// Remove `song_id` from the index, for example when its file is missing on disk.
    pub fn remove(&self, song_id: &str) {
        let (listener, had) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let had = inner.paths.remove(song_id).is_some();
            inner.relative.remove(song_id);
            (inner.listener.clone(), had)
        };
        if had {
            self.emit(listener, vec![song_id.to_owned()]);
        }
    }

    /// Return the absolute path of `song_id`, or empty when not available.
    pub fn song_path(&self, song_id: &str) -> String {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paths
            .get(song_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Return `true` when `song_id` has a complete offline file in the index.
    pub fn has_song(&self, song_id: &str) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paths
            .contains_key(song_id)
    }

    /// Return the number of indexed songs.
    pub fn count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .paths
            .len()
    }

    /// Return the absolute path where `cover_art_id` would be stored, or empty without storage.
    pub fn cover_path(&self, cover_art_id: &str) -> String {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !(inner.storage.is_valid() && !inner.storage.root().is_empty())
            || cover_art_id.is_empty()
        {
            return String::new();
        }
        inner
            .storage
            .absolute_path(&OfflineStorage::relative_cover_path(cover_art_id))
    }

    /// Return `true` when a valid storage directory is configured.
    pub fn has_storage(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.storage.is_valid() && !inner.storage.root().is_empty()
    }
}
