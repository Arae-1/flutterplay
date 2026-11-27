//! The entry of the application for the Rust objects. In `rust` mode `src/ui/main.cpp` calls `Flutterplay::AppEntry::prepare` before it makes
//! the objects and sets the `instance` pointers (a QObject cannot be made from Rust: cxx-qt gives no constructor). `Backend::start` then
//! starts the core with the platform of this function.
//!
//! The platform is the platform of the C++ application: the XDG directories as Qt makes them, the secret store of the desktop (the item
//! format of QtKeychain), and two mpv players (the second one is for the crossfade).

use std::sync::Arc;

use cxx_qt_lib::QString;
use flutterplay_core::{CoreConfig, Platform, PlayerFactory};
use flutterplay_group::log::set_log_sink;
use flutterplay_mpv::{MpvAudioPlayer, Options};
use flutterplay_platform::{AudioPlayer, PlayerEvents};
use flutterplay_platform_linux::{SecretServiceStore, XdgPaths};

use crate::runtime;
use crate::silent_player::SilentPlayer;

use ffi::group_sync_debug;

/// The name of the application. It is the application name of the C++ program, and the service name of the secret store.
const APP_NAME: &str = "flutterplay";

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Flutterplay::AppEntry"]
    extern "Rust" {
        /// Keep the platform of the application for the start of the core. Returns an empty text on success, or the reason of the failure.
        fn prepare() -> String;
        /// Let the core write its state and stop it. The call blocks for at most a few seconds.
        fn shutdown();
    }

    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The Qt log of the group sync trace (src/ui/shim/groupsynclog.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/groupsynclog.h");
        #[rust_name = "group_sync_debug"]
        fn groupSyncDebug(line: &QString);
    }
}

/// Send each line of the group module to the Qt log category "flutterplay.group.sync" at the level debug.
fn install_group_log_sink() {
    set_log_sink(Some(Arc::new(|line: &str| {
        group_sync_debug(&QString::from(line));
    })));
}

/// The player of one deck. A player that cannot start becomes a silent player. The reason goes to stderr.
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
    install_group_log_sink();
    let paths = match XdgPaths::from_env(APP_NAME) {
        Ok(paths) => paths,
        Err(error) => return error.to_string(),
    };
    runtime::prepare(
        CoreConfig::default(),
        Platform {
            tracker_clock: flutterplay_core::system_tracker_clock(),
            sleep_clock: flutterplay_core::system_tracker_clock(),
            paths: Arc::new(paths),
            secrets: Arc::new(SecretServiceStore::new(APP_NAME)),
            player: player_factory(),
            secondary_player: Some(player_factory()),
            transport: None,
            group: Some(flutterplay_platform_linux::discovery::group_platform()),
        },
    );
    String::new()
}
