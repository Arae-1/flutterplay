//! `MprisLink`, the MPRIS 2 service on D-Bus for the desktop player.
//!
//! It subscribes to `Update::Player`, `Update::Queue`, and `Update::Seeked` from the core,
//! resolves cover file paths through `Core::cover_art_file` and `Core::cover_art`, pushes
//! `MediaState` and `seeked` to `MprisService`, and maps incoming `MediaCommand` values to
//! `Core::send` or `raise_requested` / `quit_requested`.

use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{ListDiff, PlayerState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::mpris_link::{COVER_SIZE, MprisAction, MprisLink as MprisLogic};
use flutterplay_platform::{MediaCommand, MediaControls};
use flutterplay_platform_linux::mpris::{MprisConfig, MprisService};
use flutterplay_queue::QueueEntry;

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type MprisLink = super::MprisLinkRust;

        #[qsignal]
        fn raise_requested(self: Pin<&mut MprisLink>);
        #[qsignal]
        fn quit_requested(self: Pin<&mut MprisLink>);

        /// Connect to the session bus and start the MPRIS service. Return false on error.
        fn start(self: Pin<&mut MprisLink>) -> bool;
        /// Connect to a specific D-Bus address and start the MPRIS service. A test uses this.
        fn start_on_address(self: Pin<&mut MprisLink>, address: &QString) -> bool;
        /// Return the bus name owned by this instance, or an empty text before `start` or after an error.
        fn registered_name(self: &MprisLink) -> QString;
        /// Return the error text from the last failed `start` call, or an empty text on success.
        fn error_message(self: &MprisLink) -> QString;
    }

    impl cxx_qt::Threading for MprisLink {}
    impl cxx_qt::Initialize for MprisLink {}
}

pub use ffi::MprisLink;

fn mpris_config() -> MprisConfig {
    MprisConfig {
        app_name: "flutterplay".to_owned(),
        identity: "flutterplay".to_owned(),
        desktop_entry: "local.arae.flutterplay".to_owned(),
        track_path_prefix: "/local/arae/flutterplay/track".to_owned(),
    }
}

fn mpris_runtime_handle() -> tokio::runtime::Handle {
    if let Some(handle) = runtime::core_handle() {
        return handle;
    }
    static FALLBACK: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("flutterplay-mpris")
                .enable_all()
                .build()
                .expect("the fallback tokio runtime for MPRIS starts")
        })
        .handle()
        .clone()
}

/// Core updates queued for `MprisLink`.
enum Feed {
    Player(Box<PlayerState>),
    Queue(Box<ListDiff<QueueEntry>>),
    Seeked(i64),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of `MprisLink`.
#[derive(Default)]
pub struct MprisLinkRust {
    logic: MprisLogic,
    service: Option<MprisService>,
    error_message: QString,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for MprisLink {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Player(state) => Some(Feeds(vec![Feed::Player(Box::new(state.clone()))])),
                Update::Queue(diff) => Some(Feeds(vec![Feed::Queue(Box::new(diff.clone()))])),
                Update::Seeked(position_ms) => Some(Feeds(vec![Feed::Seeked(*position_ms)])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl MprisLink {
    fn start(self: Pin<&mut Self>) -> bool {
        self.start_with_address(None)
    }

    fn start_on_address(self: Pin<&mut Self>, address: &QString) -> bool {
        let text = address.to_string();
        self.start_with_address(Some(&text))
    }

    fn start_with_address(mut self: Pin<&mut Self>, address: Option<&str>) -> bool {
        if self.rust().service.is_some() {
            return true;
        }
        let handle = mpris_runtime_handle();
        let initial = self.rust().logic.media_state();
        let started = handle.block_on(async move {
            let connection = match address {
                Some(addr) => zbus::connection::Builder::address(addr).build().await?,
                None => zbus::Connection::session().await?,
            };
            MprisService::start(&connection, mpris_config(), initial).await
        });
        match started {
            Ok(service) => {
                let thread = self.qt_thread();
                service.set_command_handler(Some(Arc::new(move |command| {
                    let _ = thread.queue(move |object| object.handle_media_command(command));
                })));
                let state = self.as_mut().rust_mut().get_mut();
                state.service = Some(service);
                state.error_message = QString::default();
                if let Some(key) = state.logic.pending_cover_request() {
                    self.start_cover_fetch(key);
                }
                true
            }
            Err(error) => {
                self.as_mut().rust_mut().get_mut().error_message =
                    QString::from(error.to_string().as_str());
                false
            }
        }
    }

    fn registered_name(&self) -> QString {
        self.rust()
            .service
            .as_ref()
            .map(|service| QString::from(service.registered_name()))
            .unwrap_or_default()
    }

    fn error_message(&self) -> QString {
        self.rust().error_message.clone()
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Player(state) => self.as_mut().apply_player(*state),
                Feed::Queue(diff) => self.as_mut().apply_queue(*diff),
                Feed::Seeked(position_ms) => {
                    if let Some(service) = self.rust().service.as_ref() {
                        service.seeked(position_ms.saturating_mul(1000));
                    }
                }
            }
        }
    }

    fn apply_queue(self: Pin<&mut Self>, diff: ListDiff<QueueEntry>) {
        let ListDiff::Change { item, .. } = diff else {
            return;
        };
        let mut state = self.rust().logic.player().clone();
        if state.current_entry_id != 0 && item.id == state.current_entry_id {
            state.song = Some(item.song);
            self.apply_player(state);
        }
    }

    fn apply_player(mut self: Pin<&mut Self>, state: PlayerState) {
        let step = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .update_player(state);
        if step.state_changed {
            let media = self.rust().logic.media_state();
            if let Some(service) = self.rust().service.as_ref() {
                service.update(media);
            }
        }
        if let Some(key) = step.fetch_cover {
            self.start_cover_fetch(key);
        }
    }

    fn start_cover_fetch(self: Pin<&mut Self>, key: String) {
        let Some(core) = runtime::core() else {
            return;
        };
        let thread = self.qt_thread();
        let handle = core.runtime_handle().clone();
        handle.spawn(async move {
            let mut path = core.cover_art_file(key.clone(), COVER_SIZE).await;
            if path.is_none() && core.cover_art(key.clone(), COVER_SIZE, true).await.is_ok() {
                path = core.cover_art_file(key.clone(), COVER_SIZE).await;
            }
            let _ = thread.queue(move |object| object.apply_cover(key, path));
        });
    }

    fn apply_cover(mut self: Pin<&mut Self>, key: String, path: Option<String>) {
        let changed = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_cover_path(&key, path);
        if changed {
            let media = self.rust().logic.media_state();
            if let Some(service) = self.rust().service.as_ref() {
                service.update(media);
            }
        }
    }

    fn handle_media_command(mut self: Pin<&mut Self>, command: MediaCommand) {
        let Some(action) = self.rust().logic.handle_command(command) else {
            return;
        };
        match action {
            MprisAction::Raise => self.as_mut().raise_requested(),
            MprisAction::Quit => self.as_mut().quit_requested(),
            MprisAction::Core(cmd) => {
                if let Some(core) = runtime::core() {
                    core.send(cmd);
                }
            }
        }
    }
}
