// SPDX-License-Identifier: GPL-3.0-or-later
//! `DiscordController`, the QML singleton `Discord`: the settings and the Rich Presence of Discord.
//!
//! This module is the Qt bridge for `flutterplay_desktop_logic::discord` and `flutterplay_discord::PresenceObserver`.
//! While the C++ class `Flutterplay::DiscordController` stays in the build, this class uses the namespace `Flutterplay::Rust`.

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{PageRequest, PlayerState, SessionPhase, Update};
use flutterplay_desktop_logic::discord::{
    Discord, DiscordPlaybackMirror, DiscordSettingsStore, preview as render_preview,
};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_discord::{
    PlaybackEvent, PlaybackSource, PresenceObserver, State, TrackInfo, track_from_song,
};
use flutterplay_store::{LibraryEntity, LibraryQuery};
use tokio::sync::mpsc;

use ffi::{
    DiscordFile, discord_read_bool, discord_read_int, discord_read_text, discord_sync,
    discord_write_bool, discord_write_int, discord_write_text,
};

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The group "Discord" of the settings file. See src/ui/shim/discordfile.h.
    unsafe extern "C++" {
        include!("ui/shim/discordfile.h");
        #[namespace = "Flutterplay"]
        type DiscordFile;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/discordfile.h");

        #[rust_name = "discord_read_bool"]
        fn discordReadBool(file: &DiscordFile, key: &QString, fallback: bool) -> bool;
        #[rust_name = "discord_read_int"]
        fn discordReadInt(file: &DiscordFile, key: &QString, fallback: i32) -> i32;
        #[rust_name = "discord_read_text"]
        fn discordReadText(file: &DiscordFile, key: &QString, fallback: &QString) -> QString;
        #[rust_name = "discord_write_bool"]
        fn discordWriteBool(file: &DiscordFile, key: &QString, value: bool);
        #[rust_name = "discord_write_int"]
        fn discordWriteInt(file: &DiscordFile, key: &QString, value: i32);
        #[rust_name = "discord_write_text"]
        fn discordWriteText(file: &DiscordFile, key: &QString, value: &QString);
        #[rust_name = "discord_sync"]
        fn discordSync(file: &DiscordFile);
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, enabled, READ = enabled_value, WRITE = set_enabled, NOTIFY = changed)]
        #[qproperty(bool, can_enable, READ = can_enable_value, NOTIFY = changed)]
        #[qproperty(QString, application_id, READ = application_id_value, WRITE = set_application_id, NOTIFY = changed)]
        #[qproperty(QString, large_image_key, READ = large_image_key_value, WRITE = set_large_image_key, NOTIFY = changed)]
        #[qproperty(QString, small_image_key, READ = small_image_key_value, WRITE = set_small_image_key, NOTIFY = changed)]
        #[qproperty(bool, show_cover_art, READ = show_cover_art_value, WRITE = set_show_cover_art, NOTIFY = changed)]
        #[qproperty(QString, playing_details, READ = playing_details_value, WRITE = set_playing_details, NOTIFY = changed)]
        #[qproperty(QString, playing_state, READ = playing_state_value, WRITE = set_playing_state, NOTIFY = changed)]
        #[qproperty(QString, playing_large_text, READ = playing_large_text_value, WRITE = set_playing_large_text, NOTIFY = changed)]
        #[qproperty(QString, paused_details, READ = paused_details_value, WRITE = set_paused_details, NOTIFY = changed)]
        #[qproperty(QString, paused_state, READ = paused_state_value, WRITE = set_paused_state, NOTIFY = changed)]
        #[qproperty(QString, paused_large_text, READ = paused_large_text_value, WRITE = set_paused_large_text, NOTIFY = changed)]
        #[qproperty(QString, paused_small_text, READ = paused_small_text_value, WRITE = set_paused_small_text, NOTIFY = changed)]
        #[qproperty(bool, show_timer, READ = show_timer_value, WRITE = set_show_timer, NOTIFY = changed)]
        #[qproperty(i32, timer, READ = timer_value, WRITE = set_timer, NOTIFY = changed)]
        #[qproperty(i32, status_display, READ = status_display_value, WRITE = set_status_display, NOTIFY = changed)]
        #[qproperty(i32, connection_state, READ = connection_state_value, NOTIFY = connection_state_changed)]
        #[qproperty(i32, preview_revision, READ = preview_revision_value, NOTIFY = preview_changed)]
        type DiscordController = super::DiscordControllerRust;

        #[qsignal]
        fn changed(self: Pin<&mut DiscordController>);
        #[qsignal]
        fn connection_state_changed(self: Pin<&mut DiscordController>);
        #[qsignal]
        fn preview_changed(self: Pin<&mut DiscordController>);

        fn enabled_value(self: &DiscordController) -> bool;
        fn can_enable_value(self: &DiscordController) -> bool;
        fn application_id_value(self: &DiscordController) -> QString;
        fn large_image_key_value(self: &DiscordController) -> QString;
        fn small_image_key_value(self: &DiscordController) -> QString;
        fn show_cover_art_value(self: &DiscordController) -> bool;
        fn playing_details_value(self: &DiscordController) -> QString;
        fn playing_state_value(self: &DiscordController) -> QString;
        fn playing_large_text_value(self: &DiscordController) -> QString;
        fn paused_details_value(self: &DiscordController) -> QString;
        fn paused_state_value(self: &DiscordController) -> QString;
        fn paused_large_text_value(self: &DiscordController) -> QString;
        fn paused_small_text_value(self: &DiscordController) -> QString;
        fn show_timer_value(self: &DiscordController) -> bool;
        fn timer_value(self: &DiscordController) -> i32;
        fn status_display_value(self: &DiscordController) -> i32;
        fn connection_state_value(self: &DiscordController) -> i32;
        fn preview_revision_value(self: &DiscordController) -> i32;

        fn set_enabled(self: Pin<&mut DiscordController>, enabled: bool);
        fn set_application_id(self: Pin<&mut DiscordController>, id: &QString);
        fn set_large_image_key(self: Pin<&mut DiscordController>, key: &QString);
        fn set_small_image_key(self: Pin<&mut DiscordController>, key: &QString);
        fn set_show_cover_art(self: Pin<&mut DiscordController>, show: bool);
        fn set_playing_details(self: Pin<&mut DiscordController>, text: &QString);
        fn set_playing_state(self: Pin<&mut DiscordController>, text: &QString);
        fn set_playing_large_text(self: Pin<&mut DiscordController>, text: &QString);
        fn set_paused_details(self: Pin<&mut DiscordController>, text: &QString);
        fn set_paused_state(self: Pin<&mut DiscordController>, text: &QString);
        fn set_paused_large_text(self: Pin<&mut DiscordController>, text: &QString);
        fn set_paused_small_text(self: Pin<&mut DiscordController>, text: &QString);
        fn set_show_timer(self: Pin<&mut DiscordController>, show: bool);
        fn set_timer(self: Pin<&mut DiscordController>, timer: i32);
        fn set_status_display(self: Pin<&mut DiscordController>, status_display: i32);

        /// Render a preview of `text` for the settings page.
        #[qinvokable]
        fn preview(self: &DiscordController, text: &QString) -> QString;

        /// Set the texts, the image keys, and the timer options to their defaults.
        #[qinvokable]
        fn reset_to_defaults(self: Pin<&mut DiscordController>);

        /// Attach the settings file once after construction. Not for QML.
        unsafe fn attach(self: Pin<&mut DiscordController>, file: *mut DiscordFile);

        /// Remove the activity and close the Discord connection. Not for QML.
        fn shutdown(self: Pin<&mut DiscordController>);

        /// Set the local socket directory for tests. Not for QML.
        fn set_socket_directory(self: Pin<&mut DiscordController>, directory: &QString);

        /// Set the retry delay in milliseconds for tests. Not for QML.
        fn set_retry_delay_ms(self: Pin<&mut DiscordController>, delay_ms: i32);
    }

    impl cxx_qt::Threading for DiscordController {}
    impl cxx_qt::Initialize for DiscordController {}
}

pub use ffi::DiscordController;

fn state_to_int(state: State) -> i32 {
    match state {
        State::Stopped => 0,
        State::NotFound => 1,
        State::Connecting => 2,
        State::Connected => 3,
        State::Rejected => 4,
    }
}

fn observer_runtime_handle() -> tokio::runtime::Handle {
    if let Some(handle) = runtime::core_handle() {
        return handle;
    }
    static FALLBACK: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("flutterplay-discord")
                .enable_all()
                .build()
                .expect("the fallback tokio runtime for Discord starts")
        })
        .handle()
        .clone()
}

/// What this object reads from the core updates.
enum Feed {
    Player(Box<PlayerState>),
    Event(PlaybackEvent),
    Session { epoch: u64, ready: bool },
    LibraryChanged,
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The settings file as the rules see it.
struct FileStore<'a>(&'a DiscordFile);

impl DiscordSettingsStore for FileStore<'_> {
    fn read_bool(&self, key: &str, default: bool) -> bool {
        discord_read_bool(self.0, &QString::from(key), default)
    }

    fn read_int(&self, key: &str, default: i32) -> i32 {
        discord_read_int(self.0, &QString::from(key), default)
    }

    fn read_text(&self, key: &str, default: &str) -> String {
        discord_read_text(self.0, &QString::from(key), &QString::from(default)).to_string()
    }

    fn write_bool(&mut self, key: &str, value: bool) {
        discord_write_bool(self.0, &QString::from(key), value);
    }

    fn write_int(&mut self, key: &str, value: i32) {
        discord_write_int(self.0, &QString::from(key), value);
    }

    fn write_text(&mut self, key: &str, value: &str) {
        discord_write_text(self.0, &QString::from(key), &QString::from(value));
    }

    fn sync(&mut self) {
        discord_sync(self.0);
    }
}

/// The store of an object that has no file. It keeps nothing.
struct NullStore;

impl DiscordSettingsStore for NullStore {
    fn read_bool(&self, _key: &str, default: bool) -> bool {
        default
    }

    fn read_int(&self, _key: &str, default: i32) -> i32 {
        default
    }

    fn read_text(&self, _key: &str, default: &str) -> String {
        default.to_string()
    }

    fn write_bool(&mut self, _key: &str, _value: bool) {}

    fn write_int(&mut self, _key: &str, _value: i32) {}

    fn write_text(&mut self, _key: &str, _value: &str) {}

    fn sync(&mut self) {}
}

/// The state of the object.
pub struct DiscordControllerRust {
    discord: Discord,
    file: Option<*mut DiscordFile>,
    mirror: Arc<DiscordPlaybackMirror>,
    pending_events: Option<mpsc::UnboundedReceiver<PlaybackEvent>>,
    observer: Option<Arc<PresenceObserver>>,
    handle: tokio::runtime::Handle,
    watcher: Option<tokio::task::JoinHandle<()>>,
    connection_state: i32,
    preview_revision: i32,
    library_song: Option<TrackInfo>,
    library_generation: u64,
    cover_art_generation: u64,
    last_cover_key: Option<(String, String)>,
    last_session: Option<(u64, bool)>,
    registration: Option<Registration>,
}

impl Default for DiscordControllerRust {
    fn default() -> Self {
        let (mirror, rx) = DiscordPlaybackMirror::channel();
        Self {
            discord: Discord::new(),
            file: None,
            mirror,
            pending_events: Some(rx),
            observer: None,
            handle: observer_runtime_handle(),
            watcher: None,
            connection_state: state_to_int(State::Stopped),
            preview_revision: 0,
            library_song: None,
            library_generation: 0,
            cover_art_generation: 0,
            last_cover_key: None,
            last_session: None,
            registration: None,
        }
    }
}

impl Drop for DiscordControllerRust {
    fn drop(&mut self) {
        if let Some(watcher) = self.watcher.take() {
            watcher.abort();
        }
    }
}

impl cxx_qt::Initialize for DiscordController {
    fn initialize(mut self: Pin<&mut Self>) {
        let (handle, mirror, rx) = {
            let state = self.as_mut().rust_mut().get_mut();
            (
                state.handle.clone(),
                Arc::clone(&state.mirror),
                state.pending_events.take(),
            )
        };
        if let Some(rx) = rx {
            let observer = {
                let _guard = handle.enter();
                Arc::new(PresenceObserver::new(mirror as Arc<dyn PlaybackSource>, rx))
            };
            let mut states = observer.client().subscribe();
            let thread = self.qt_thread();
            let watcher = handle.spawn(async move {
                while states.changed().await.is_ok() {
                    let next = state_to_int(*states.borrow_and_update());
                    if thread
                        .queue(move |controller| controller.apply_connection_state(next))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            let state = self.as_mut().rust_mut().get_mut();
            state.observer = Some(observer);
            state.watcher = Some(watcher);
        }

        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Player(player) => Some(Feeds(vec![Feed::Player(Box::new(player.clone()))])),
                Update::PlayBegan(_) => Some(Feeds(vec![Feed::Event(PlaybackEvent::PlayBegan)])),
                Update::PlayEnded => Some(Feeds(vec![Feed::Event(PlaybackEvent::PlayEnded)])),
                Update::Seeked(_) => Some(Feeds(vec![Feed::Event(PlaybackEvent::Seeked)])),
                Update::EngineSpeedChanged(speed) => Some(Feeds(vec![Feed::Event(
                    PlaybackEvent::EngineSpeedChanged(*speed),
                )])),
                Update::Session(session) => Some(Feeds(vec![Feed::Session {
                    epoch: session.server_epoch,
                    ready: session.phase == SessionPhase::Ready,
                }])),
                Update::LibraryChanged { .. } => Some(Feeds(vec![Feed::LibraryChanged])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
        if runtime::core().is_some() {
            self.as_mut().read_library_song();
        }
    }
}

impl DiscordController {
    unsafe fn attach(mut self: Pin<&mut Self>, file: *mut DiscordFile) {
        // SAFETY: the factory gives a file that lives while the object lives.
        let store = FileStore(unsafe { &*file });
        let loaded = Discord::load(&store);
        let settings = loaded.settings().clone();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.file = Some(file);
            state.discord = loaded;
        }
        if let Some(observer) = &self.rust().observer {
            observer.set_settings(settings);
        }
        self.as_mut().maybe_resolve_cover_art();
    }

    fn shutdown(mut self: Pin<&mut Self>) {
        let observer = self.rust().observer.clone();
        let handle = self.rust().handle.clone();
        if let Some(observer) = observer {
            handle.block_on(observer.shutdown());
        }
        self.as_mut()
            .apply_connection_state(state_to_int(State::Stopped));
    }

    fn set_socket_directory(self: Pin<&mut Self>, directory: &QString) {
        if let Some(observer) = &self.rust().observer {
            let path = PathBuf::from(directory.to_string());
            observer.client().set_socket_directories(vec![path]);
        }
    }

    fn set_retry_delay_ms(self: Pin<&mut Self>, delay_ms: i32) {
        if let Some(observer) = &self.rust().observer {
            let delay = u64::try_from(delay_ms).unwrap_or(1).max(1);
            observer.client().set_retry_delays_ms(vec![delay]);
        }
    }

    fn apply_connection_state(mut self: Pin<&mut Self>, next: i32) {
        if self.rust().connection_state == next {
            return;
        }
        self.as_mut().rust_mut().get_mut().connection_state = next;
        self.as_mut().connection_state_changed();
    }

    fn change_preview(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().preview_revision += 1;
        self.as_mut().preview_changed();
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Player(player) => {
                    if self.rust().mirror.apply_player_state(&player) {
                        self.as_mut().change_preview();
                    }
                    self.as_mut().maybe_resolve_cover_art();
                }
                Feed::Event(event) => {
                    if self.rust().mirror.apply_event(event) {
                        self.as_mut().change_preview();
                    }
                }
                Feed::Session { epoch, ready } => {
                    let previous = self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .last_session
                        .replace((epoch, ready));
                    let changed = match previous {
                        None => ready,
                        Some((old_epoch, old_ready)) => old_epoch != epoch || old_ready != ready,
                    };
                    if changed {
                        if ready {
                            self.as_mut().read_library_song();
                        } else {
                            let state = self.as_mut().rust_mut().get_mut();
                            state.library_generation += 1;
                            state.library_song = None;
                            self.as_mut().change_preview();
                        }
                    }
                }
                Feed::LibraryChanged => {
                    self.as_mut().read_library_song();
                }
            }
        }
    }

    fn read_library_song(mut self: Pin<&mut Self>) {
        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            state.library_generation += 1;
            state.library_generation
        };
        let Some(core) = runtime::core() else {
            let state = self.as_mut().rust_mut().get_mut();
            state.library_song = None;
            self.as_mut().change_preview();
            return;
        };
        let thread = self.qt_thread();
        let handle = self.rust().handle.clone();
        handle.spawn(async move {
            let query = LibraryQuery {
                entity: LibraryEntity::Song,
                ..LibraryQuery::default()
            };
            let track = core
                .songs(
                    query,
                    PageRequest {
                        offset: 0,
                        limit: 1,
                    },
                )
                .await
                .ok()
                .and_then(|page| page.items.into_iter().next())
                .map(|song| track_from_song(&song));
            let _ = thread.queue(move |controller| {
                controller.finish_library_song(generation, track);
            });
        });
    }

    fn finish_library_song(mut self: Pin<&mut Self>, generation: u64, track: Option<TrackInfo>) {
        if generation != self.rust().library_generation {
            return;
        }
        self.as_mut().rust_mut().get_mut().library_song = track;
        self.as_mut().change_preview();
    }

    fn maybe_resolve_cover_art(mut self: Pin<&mut Self>) {
        let should_resolve = {
            let settings = self.rust().discord.settings();
            settings.enabled && settings.can_enable() && settings.show_cover_art
        };
        if !should_resolve {
            let state = self.as_mut().rust_mut().get_mut();
            state.cover_art_generation += 1;
            state.last_cover_key = None;
            state.mirror.set_cover_art_url(None);
            return;
        }

        let song = self.rust().mirror.current_song();
        let Some(song) = song else {
            let state = self.as_mut().rust_mut().get_mut();
            state.cover_art_generation += 1;
            state.last_cover_key = None;
            state.mirror.set_cover_art_url(None);
            return;
        };

        let album = song.album_name.trim().to_owned();
        if album.is_empty() {
            let state = self.as_mut().rust_mut().get_mut();
            state.cover_art_generation += 1;
            state.last_cover_key = None;
            state.mirror.set_cover_art_url(None);
            return;
        }

        let artist = song.artist_name.trim().to_owned();
        let key = (album.to_lowercase(), artist.to_lowercase());
        if self.rust().last_cover_key.as_ref() == Some(&key) {
            return;
        }

        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            state.last_cover_key = Some(key);
            state.cover_art_generation += 1;
            state.mirror.set_cover_art_url(None);
            state.cover_art_generation
        };

        let Some(core) = runtime::core() else {
            return;
        };
        let thread = self.qt_thread();
        let handle = self.rust().handle.clone();
        handle.spawn(async move {
            let url = core.resolve_album_cover_url(album, artist).await;
            let _ = thread.queue(move |controller| {
                controller.finish_cover_art(generation, url);
            });
        });
    }

    fn finish_cover_art(self: Pin<&mut Self>, generation: u64, url: Option<String>) {
        if generation != self.rust().cover_art_generation {
            return;
        }
        self.rust().mirror.set_cover_art_url(url);
    }

    fn change_with(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut Discord, &mut dyn DiscordSettingsStore) -> bool,
    ) {
        let next_settings = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = match state.file {
                // SAFETY: the factory gives a file that lives while the object lives.
                Some(file) => change(&mut state.discord, &mut FileStore(unsafe { &*file })),
                None => change(&mut state.discord, &mut NullStore),
            };
            changed.then(|| state.discord.settings().clone())
        };
        if let Some(settings) = next_settings {
            if let Some(observer) = &self.rust().observer {
                observer.set_settings(settings);
            }
            self.as_mut().maybe_resolve_cover_art();
            self.as_mut().changed();
        }
    }

    fn enabled_value(&self) -> bool {
        self.rust().discord.enabled()
    }

    fn can_enable_value(&self) -> bool {
        self.rust().discord.can_enable()
    }

    fn application_id_value(&self) -> QString {
        QString::from(self.rust().discord.application_id())
    }

    fn large_image_key_value(&self) -> QString {
        QString::from(self.rust().discord.large_image_key())
    }

    fn small_image_key_value(&self) -> QString {
        QString::from(self.rust().discord.small_image_key())
    }

    fn show_cover_art_value(&self) -> bool {
        self.rust().discord.show_cover_art()
    }

    fn playing_details_value(&self) -> QString {
        QString::from(self.rust().discord.playing_details())
    }

    fn playing_state_value(&self) -> QString {
        QString::from(self.rust().discord.playing_state())
    }

    fn playing_large_text_value(&self) -> QString {
        QString::from(self.rust().discord.playing_large_text())
    }

    fn paused_details_value(&self) -> QString {
        QString::from(self.rust().discord.paused_details())
    }

    fn paused_state_value(&self) -> QString {
        QString::from(self.rust().discord.paused_state())
    }

    fn paused_large_text_value(&self) -> QString {
        QString::from(self.rust().discord.paused_large_text())
    }

    fn paused_small_text_value(&self) -> QString {
        QString::from(self.rust().discord.paused_small_text())
    }

    fn show_timer_value(&self) -> bool {
        self.rust().discord.show_timer()
    }

    fn timer_value(&self) -> i32 {
        self.rust().discord.timer()
    }

    fn status_display_value(&self) -> i32 {
        self.rust().discord.status_display()
    }

    fn connection_state_value(&self) -> i32 {
        self.rust().connection_state
    }

    fn preview_revision_value(&self) -> i32 {
        self.rust().preview_revision
    }

    fn set_enabled(self: Pin<&mut Self>, enabled: bool) {
        self.change_with(|discord, store| discord.set_enabled(store, enabled));
    }

    fn set_application_id(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.change_with(|discord, store| discord.set_application_id(store, &id));
    }

    fn set_large_image_key(self: Pin<&mut Self>, key: &QString) {
        let key = key.to_string();
        self.change_with(|discord, store| discord.set_large_image_key(store, &key));
    }

    fn set_small_image_key(self: Pin<&mut Self>, key: &QString) {
        let key = key.to_string();
        self.change_with(|discord, store| discord.set_small_image_key(store, &key));
    }

    fn set_show_cover_art(self: Pin<&mut Self>, show: bool) {
        self.change_with(|discord, store| discord.set_show_cover_art(store, show));
    }

    fn set_playing_details(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_playing_details(store, &text));
    }

    fn set_playing_state(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_playing_state(store, &text));
    }

    fn set_playing_large_text(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_playing_large_text(store, &text));
    }

    fn set_paused_details(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_paused_details(store, &text));
    }

    fn set_paused_state(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_paused_state(store, &text));
    }

    fn set_paused_large_text(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_paused_large_text(store, &text));
    }

    fn set_paused_small_text(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.change_with(|discord, store| discord.set_paused_small_text(store, &text));
    }

    fn set_show_timer(self: Pin<&mut Self>, show: bool) {
        self.change_with(|discord, store| discord.set_show_timer(store, show));
    }

    fn set_timer(self: Pin<&mut Self>, timer: i32) {
        self.change_with(|discord, store| discord.set_timer(store, timer));
    }

    fn set_status_display(self: Pin<&mut Self>, status_display: i32) {
        self.change_with(|discord, store| discord.set_status_display(store, status_display));
    }

    fn preview(&self, text: &QString) -> QString {
        let loaded = self.rust().mirror.loaded_track();
        let speed = self.rust().mirror.current_speed();
        let text = text.to_string();
        let rendered = render_preview(
            &text,
            loaded.as_ref(),
            self.rust().library_song.as_ref(),
            speed,
        );
        QString::from(&rendered)
    }

    fn reset_to_defaults(self: Pin<&mut Self>) {
        self.change_with(|discord, store| discord.reset_to_defaults(store));
    }
}
