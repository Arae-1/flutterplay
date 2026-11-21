//! The entry of the application for the Rust objects. In `rust` mode `src/ui/main.cpp` calls `Araeplay::AppEntry::prepare` before it makes
//! the objects and sets the `instance` pointers (a QObject cannot be made from Rust: cxx-qt gives no constructor). `Backend::start` then
//! starts the core with the platform of this function.
//!
//! The platform is the platform of the C++ application: the XDG directories as Qt makes them, the secret store of the desktop (the item
//! format of QtKeychain), and two mpv players (the second one is for the crossfade).

use std::sync::Arc;

use araeplay_core::{CoreConfig, Platform, PlayerFactory};
use araeplay_mpv::{MpvAudioPlayer, Options};
use araeplay_platform::{AudioPlayer, PlayerEvents};
use araeplay_platform_linux::{SecretServiceStore, XdgPaths};

use crate::runtime;
use crate::silent_player::SilentPlayer;

/// The name of the application. It is the application name of the C++ program, and the service name of the secret store.
const APP_NAME: &str = "araeplay";

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Araeplay::AppEntry"]
    extern "Rust" {
        /// Keep the platform of the application for the start of the core. Returns an empty text on success, or the reason of the failure.
        fn prepare() -> String;
        /// Let the core write its state and stop it. The call blocks for at most a few seconds.
        fn shutdown();
    }
}

/// The player of one deck. A player that cannot start is replaced by a silent player. The reason goes to stderr.
fn player_factory() -> PlayerFactory {
    Box::new(|events: Arc<dyn PlayerEvents>| -> Arc<dyn AudioPlayer> {
        match MpvAudioPlayer::new(&Options::default(), events) {
            Ok(player) => Arc::new(player),
            Err(error) => {
                eprintln!("The audio player cannot start: {error}");
                Arc::new(SilentPlayer)
            }
        }
    })
}

fn shutdown() {
    runtime::shutdown();
}

fn prepare() -> String {
    let paths = match XdgPaths::from_env(APP_NAME) {
        Ok(paths) => paths,
        Err(error) => return error.to_string(),
    };
    runtime::prepare(
        CoreConfig::default(),
        Platform {
            tracker_clock: araeplay_core::system_tracker_clock(),
            sleep_clock: araeplay_core::system_tracker_clock(),
            paths: Arc::new(paths),
            secrets: Arc::new(SecretServiceStore::new(APP_NAME)),
            player: player_factory(),
            secondary_player: Some(player_factory()),
            transport: None,
            group: Some(araeplay_platform_linux::discovery::group_platform()),
        },
    );
    String::new()
}
