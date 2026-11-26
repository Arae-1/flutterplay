// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers that the tests of the handle share: a listener that collects the updates, a player and a secret store
//! that do nothing, and the waits.

use std::sync::{Arc, Mutex};

use crate::handle::UpdateListener;
use crate::library::ListFilter;
use crate::playback::PlayerView;
use crate::player::{ForeignAudioPlayer, LoadSpec, NextTrackSpec, PlayerEventSink};
use crate::secrets::ForeignSecretStore;
use crate::session::CoreUpdate;

/// Collects the updates that the core sends to Kotlin.
#[derive(Default)]
pub(crate) struct Collector(Mutex<Vec<CoreUpdate>>);

impl UpdateListener for Collector {
    fn on_update(&self, update: CoreUpdate) {
        self.0.lock().expect("lock").push(update);
    }
}

impl Collector {
    /// The state of the player and the play order, as the last updates give them.
    pub(crate) fn last_player(&self) -> Option<PlayerView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Player { player } => Some(player.clone()),
                _ => None,
            })
    }

    pub(crate) fn notices(&self) -> Vec<crate::notices::NoticeView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .filter_map(|update| match update {
                CoreUpdate::Notice { notice } => Some(notice.clone()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn session_ready(&self) -> bool {
        self.0.lock().expect("lock").iter().any(|update| {
            matches!(update, CoreUpdate::Session { session } if session.phase == crate::session::PhaseView::Ready)
        })
    }

    pub(crate) fn last_up_next(&self) -> Option<Vec<u64>> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::UpNext { entry_ids } => Some(entry_ids.clone()),
                _ => None,
            })
    }
}

/// A player that does nothing. It reports the capabilities of the player of Android through the bridge.
pub(crate) struct SilentPlayer;

impl ForeignAudioPlayer for SilentPlayer {
    fn attach(&self, _events: Arc<PlayerEventSink>) {}
    fn load(&self, _request: LoadSpec) {}
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_pitch_correction(&self, _enabled: bool) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_next(&self, _next: Option<NextTrackSpec>) {}
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        false
    }
}

pub(crate) struct NoSecrets;

#[async_trait::async_trait]
impl ForeignSecretStore for NoSecrets {
    async fn get(&self, _key: String) -> Result<Option<String>, crate::secrets::SecretFailure> {
        Ok(None)
    }
    async fn put(
        &self,
        _key: String,
        _secret: String,
    ) -> Result<(), crate::secrets::SecretFailure> {
        Ok(())
    }
    async fn delete(&self, _key: String) -> Result<(), crate::secrets::SecretFailure> {
        Ok(())
    }
}

pub(crate) fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !condition() {
        assert!(
            std::time::Instant::now() < end,
            "timeout while waiting for: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub(crate) fn plain_filter(own_playlists_only: bool) -> ListFilter {
    ListFilter {
        sort: None,
        album_id: String::new(),
        artist_id: String::new(),
        genre: String::new(),
        playlist_id: String::new(),
        starred_only: false,
        own_playlists_only,
        text: String::new(),
    }
}

/// Run `check` until it is true. `check` reads the core through the async calls of the handle.
pub(crate) fn until_async<F: std::future::Future<Output = bool>>(
    runtime: &tokio::runtime::Runtime,
    what: &str,
    mut check: impl FnMut() -> F,
) {
    wait_for(what, || runtime.block_on(check()));
}

/// A player that remembers what the core loads. Tests read the loads to see which address the core gives to the player.
#[derive(Default)]
pub(crate) struct RecordingPlayer {
    loads: Mutex<Vec<LoadSpec>>,
}

impl RecordingPlayer {
    pub(crate) fn loads(&self) -> Vec<LoadSpec> {
        self.loads.lock().expect("lock").clone()
    }
}

impl ForeignAudioPlayer for RecordingPlayer {
    fn attach(&self, _events: Arc<PlayerEventSink>) {}
    fn load(&self, request: LoadSpec) {
        self.loads.lock().expect("lock").push(request);
    }
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_pitch_correction(&self, _enabled: bool) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_next(&self, _next: Option<NextTrackSpec>) {}
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        false
    }
}
