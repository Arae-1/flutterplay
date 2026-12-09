// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure Rust platform traits and plain data types.
//!
//! This crate defines the boundary between the core and platform adapters such as desktop (mpv,
//! zbus, oo7, mdns-sd) and Android (Media3, Keystore, NsdManager, WorkManager). It contains no
//! implementations and no Qt, KDE, tokio, zbus, mdns-sd, or oo7 dependencies.

pub mod audio;
pub mod discovery;
pub mod downloads;
pub mod media;
pub mod network;
pub mod notify;
pub mod paths;
pub mod secrets;
pub mod shortcuts;
pub mod tray;

pub use audio::{
    AnalysisFrame, AudioDeviceInfo, AudioOutputSettings, AudioPlayer, EngineState, EqSettings,
    LoadRequest, NextTrack, PlayerCaps, PlayerEvents, PositionSample, StreamInfo,
};
pub use discovery::{DiscoveredService, DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher};
pub use downloads::{
    DownloadEvent, DownloadOutcome, DownloadProgress, DownloadRequest, Downloader,
};
pub use media::{
    MediaCommand, MediaControls, MediaMetadata, MediaPlaybackState, MediaRepeatMode, MediaState,
};
pub use network::{NetworkState, NetworkStatus};
pub use notify::{Notification, NotificationKind, Notifier};
pub use paths::Paths;
pub use secrets::{BoxFuture, SecretError, SecretStore};
pub use shortcuts::{GLOBAL_ACTIONS, ShortcutActivation, ShortcutBinding, Shortcuts};
pub use tray::{Tray, TrayEvent, TrayMenuEntry, TrayMenuItem};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[test]
    fn analysis_frame_defaults_to_silence() {
        let frame = AnalysisFrame::default();
        assert_eq!(frame.band_db.len(), AnalysisFrame::BANDS);
        assert!(
            frame
                .band_db
                .iter()
                .all(|&v| v == AnalysisFrame::SILENCE_DB)
        );
        assert_eq!(frame.minimum, 0.0);
        assert_eq!(frame.maximum, 0.0);
    }

    #[test]
    fn equalizer_defaults_match_flat_auto_headroom() {
        let eq = EqSettings::default();
        assert!(!eq.enabled);
        assert!(eq.auto_headroom);
        assert_eq!(eq.preamp_db, 0.0);
        assert_eq!(eq.gains_db, [0.0; EqSettings::BANDS]);
        assert_eq!(EqSettings::FREQUENCIES_HZ[0], 31.25);
        assert_eq!(EqSettings::FREQUENCIES_HZ[9], 16000.0);
    }

    #[test]
    fn network_state_default_online_check() {
        struct StubNetwork(NetworkStatus);
        impl NetworkState for StubNetwork {
            fn status(&self) -> NetworkStatus {
                self.0
            }
            fn set_listener(&self, _: Option<Arc<dyn Fn(NetworkStatus) + Send + Sync>>) {}
        }

        assert!(!StubNetwork(NetworkStatus::Unknown).is_online());
        assert!(!StubNetwork(NetworkStatus::Offline).is_online());
        assert!(StubNetwork(NetworkStatus::Online).is_online());
        assert!(StubNetwork(NetworkStatus::Metered).is_online());
        assert!(
            StubNetwork(NetworkStatus::Online)
                .acquire_multicast_lock()
                .is_none()
        );
    }

    #[test]
    fn secret_error_implements_std_error() {
        let err = SecretError::new("denied");
        assert_eq!(err.to_string(), "denied");
        let _: &dyn std::error::Error = &err;
    }

    #[test]
    fn platform_traits_are_object_safe() {
        fn assert_send_sync<T: ?Sized + Send + Sync>() {}

        assert_send_sync::<dyn AudioPlayer>();
        assert_send_sync::<dyn PlayerEvents>();
        assert_send_sync::<dyn SecretStore>();
        assert_send_sync::<dyn DiscoveryPublisher>();
        assert_send_sync::<dyn DiscoveryBrowser>();
        assert_send_sync::<dyn Downloader>();
        assert_send_sync::<dyn MediaControls>();
        assert_send_sync::<dyn Notifier>();
        assert_send_sync::<dyn Tray>();
        assert_send_sync::<dyn Shortcuts>();
        assert_send_sync::<dyn Paths>();
        assert_send_sync::<dyn NetworkState>();

        let service = DiscoveredService {
            key: "k".to_owned(),
            host_name: "h.local".to_owned(),
            addresses: Vec::new(),
            port: 1234,
            txt: BTreeMap::new(),
        };
        assert_eq!(service.port, 1234);
    }
}
