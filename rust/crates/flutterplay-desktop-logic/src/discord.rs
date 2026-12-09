// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules of `DiscordController`: the settings in the group "Discord", the playback mirror, and the text previews.
//!
//! It is the Rust port of the non-Qt rules of the C++ class `DiscordController` (`src/ui/glue/discordcontroller.cpp`).
//! The feature is off by default and has no application ID by default.
//! The switch cannot go on without a valid application ID.

use std::sync::Mutex;

use flutterplay_core::PlayerState;
use flutterplay_discord::{
    PlaybackEvent, PlaybackSource, PresenceSettings, PresenceStatusText, PresenceTimer, TrackInfo,
    fit_field_text, render_field, track_from_song,
};
use flutterplay_types::Song;
use tokio::sync::mpsc;

/// The group of the configuration file for Discord.
pub const DISCORD_GROUP: &str = "Discord";
const ENABLED_KEY: &str = "Enabled";
const APPLICATION_ID_KEY: &str = "ApplicationId";
const LARGE_IMAGE_KEY: &str = "LargeImageKey";
const SMALL_IMAGE_KEY: &str = "SmallImageKey";
const PLAYING_DETAILS_KEY: &str = "PlayingDetails";
const PLAYING_STATE_KEY: &str = "PlayingState";
const PLAYING_LARGE_TEXT_KEY: &str = "PlayingLargeText";
const PAUSED_DETAILS_KEY: &str = "PausedDetails";
const PAUSED_STATE_KEY: &str = "PausedState";
const PAUSED_LARGE_TEXT_KEY: &str = "PausedLargeText";
const PAUSED_SMALL_TEXT_KEY: &str = "PausedSmallText";
const SHOW_COVER_ART_KEY: &str = "ShowCoverArt";
const SHOW_TIMER_KEY: &str = "ShowTimer";
const TIMER_KEY: &str = "Timer";
const STATUS_DISPLAY_KEY: &str = "StatusDisplay";

/// The stored settings of the group "Discord".
pub trait DiscordSettingsStore {
    fn read_bool(&self, key: &str, default: bool) -> bool;
    fn read_int(&self, key: &str, default: i32) -> i32;
    fn read_text(&self, key: &str, default: &str) -> String;
    fn write_bool(&mut self, key: &str, value: bool);
    fn write_int(&mut self, key: &str, value: i32);
    fn write_text(&mut self, key: &str, value: &str);
    fn sync(&mut self);
}

/// Convert a number in the range 0 to 2 into a `PresenceTimer`.
pub fn timer_from_int(value: i32) -> PresenceTimer {
    match value.clamp(0, 2) {
        0 => PresenceTimer::Elapsed,
        1 => PresenceTimer::Remaining,
        _ => PresenceTimer::Bar,
    }
}

/// Convert a `PresenceTimer` into its integer value.
pub fn timer_to_int(timer: PresenceTimer) -> i32 {
    match timer {
        PresenceTimer::Elapsed => 0,
        PresenceTimer::Remaining => 1,
        PresenceTimer::Bar => 2,
    }
}

/// Convert a number in the range 0 to 2 into a `PresenceStatusText`.
pub fn status_display_from_int(value: i32) -> PresenceStatusText {
    match value.clamp(0, 2) {
        0 => PresenceStatusText::ApplicationName,
        1 => PresenceStatusText::State,
        _ => PresenceStatusText::Details,
    }
}

/// Convert a `PresenceStatusText` into its integer value.
pub fn status_display_to_int(status: PresenceStatusText) -> i32 {
    match status {
        PresenceStatusText::ApplicationName => 0,
        PresenceStatusText::State => 1,
        PresenceStatusText::Details => 2,
    }
}

/// Read the Discord settings from `store`.
pub fn load_settings(store: &dyn DiscordSettingsStore) -> PresenceSettings {
    let defaults = PresenceSettings::default();
    let mut settings = PresenceSettings {
        application_id: store
            .read_text(APPLICATION_ID_KEY, &defaults.application_id)
            .trim()
            .to_owned(),
        ..defaults
    };
    // Keep the switch off without a valid ID, also when the file says on.
    settings.enabled = store.read_bool(ENABLED_KEY, false) && settings.can_enable();
    settings.large_image_key = store.read_text(LARGE_IMAGE_KEY, &settings.large_image_key);
    settings.small_image_key = store.read_text(SMALL_IMAGE_KEY, &settings.small_image_key);
    settings.playing.details = store.read_text(PLAYING_DETAILS_KEY, &settings.playing.details);
    settings.playing.state = store.read_text(PLAYING_STATE_KEY, &settings.playing.state);
    settings.playing.large_image_text =
        store.read_text(PLAYING_LARGE_TEXT_KEY, &settings.playing.large_image_text);
    settings.paused.details = store.read_text(PAUSED_DETAILS_KEY, &settings.paused.details);
    settings.paused.state = store.read_text(PAUSED_STATE_KEY, &settings.paused.state);
    settings.paused.large_image_text =
        store.read_text(PAUSED_LARGE_TEXT_KEY, &settings.paused.large_image_text);
    settings.paused.small_image_text =
        store.read_text(PAUSED_SMALL_TEXT_KEY, &settings.paused.small_image_text);
    settings.show_cover_art = store.read_bool(SHOW_COVER_ART_KEY, settings.show_cover_art);
    settings.show_timer = store.read_bool(SHOW_TIMER_KEY, settings.show_timer);
    settings.timer = timer_from_int(store.read_int(TIMER_KEY, timer_to_int(settings.timer)));
    settings.status_text = status_display_from_int(store.read_int(
        STATUS_DISPLAY_KEY,
        status_display_to_int(settings.status_text),
    ));
    settings
}

/// Write `settings` to `store` and sync `store`.
pub fn store_settings(store: &mut dyn DiscordSettingsStore, settings: &PresenceSettings) {
    store.write_bool(ENABLED_KEY, settings.enabled);
    store.write_text(APPLICATION_ID_KEY, &settings.application_id);
    store.write_text(LARGE_IMAGE_KEY, &settings.large_image_key);
    store.write_text(SMALL_IMAGE_KEY, &settings.small_image_key);
    store.write_text(PLAYING_DETAILS_KEY, &settings.playing.details);
    store.write_text(PLAYING_STATE_KEY, &settings.playing.state);
    store.write_text(PLAYING_LARGE_TEXT_KEY, &settings.playing.large_image_text);
    store.write_text(PAUSED_DETAILS_KEY, &settings.paused.details);
    store.write_text(PAUSED_STATE_KEY, &settings.paused.state);
    store.write_text(PAUSED_LARGE_TEXT_KEY, &settings.paused.large_image_text);
    store.write_text(PAUSED_SMALL_TEXT_KEY, &settings.paused.small_image_text);
    store.write_bool(SHOW_COVER_ART_KEY, settings.show_cover_art);
    store.write_bool(SHOW_TIMER_KEY, settings.show_timer);
    store.write_int(TIMER_KEY, timer_to_int(settings.timer));
    store.write_int(
        STATUS_DISPLAY_KEY,
        status_display_to_int(settings.status_text),
    );
    store.sync();
}

/// The state of the Discord settings controller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discord {
    settings: PresenceSettings,
}

impl Discord {
    /// Create a controller with the default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a controller with `settings`.
    pub fn with_settings(settings: PresenceSettings) -> Self {
        Self { settings }
    }

    /// Read the settings from `store`.
    pub fn load(store: &dyn DiscordSettingsStore) -> Self {
        Self::with_settings(load_settings(store))
    }

    /// Return the current settings.
    pub fn settings(&self) -> &PresenceSettings {
        &self.settings
    }

    /// Write the current settings to `store`.
    pub fn store(&self, store: &mut dyn DiscordSettingsStore) {
        store_settings(store, &self.settings);
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    /// Return true when the application ID is valid.
    pub fn can_enable(&self) -> bool {
        self.settings.can_enable()
    }

    pub fn application_id(&self) -> &str {
        &self.settings.application_id
    }

    pub fn large_image_key(&self) -> &str {
        &self.settings.large_image_key
    }

    pub fn small_image_key(&self) -> &str {
        &self.settings.small_image_key
    }

    pub fn playing_details(&self) -> &str {
        &self.settings.playing.details
    }

    pub fn playing_state(&self) -> &str {
        &self.settings.playing.state
    }

    pub fn playing_large_text(&self) -> &str {
        &self.settings.playing.large_image_text
    }

    pub fn paused_details(&self) -> &str {
        &self.settings.paused.details
    }

    pub fn paused_state(&self) -> &str {
        &self.settings.paused.state
    }

    pub fn paused_large_text(&self) -> &str {
        &self.settings.paused.large_image_text
    }

    pub fn paused_small_text(&self) -> &str {
        &self.settings.paused.small_image_text
    }

    pub fn show_cover_art(&self) -> bool {
        self.settings.show_cover_art
    }

    pub fn show_timer(&self) -> bool {
        self.settings.show_timer
    }

    pub fn timer(&self) -> i32 {
        timer_to_int(self.settings.timer)
    }

    pub fn status_display(&self) -> i32 {
        status_display_to_int(self.settings.status_text)
    }

    /// Turn the switch on or off. Turning on has no effect while `can_enable()` is false.
    pub fn set_enabled(&mut self, store: &mut dyn DiscordSettingsStore, enabled: bool) -> bool {
        let mut next = self.settings.clone();
        next.enabled = enabled && next.can_enable();
        self.apply(store, next)
    }

    /// Set the application ID. Remove spaces at the ends. Switch the feature off when the ID is not valid.
    pub fn set_application_id(&mut self, store: &mut dyn DiscordSettingsStore, id: &str) -> bool {
        let mut next = self.settings.clone();
        next.application_id = id.trim().to_owned();
        next.enabled = next.enabled && next.can_enable();
        self.apply(store, next)
    }

    pub fn set_large_image_key(&mut self, store: &mut dyn DiscordSettingsStore, key: &str) -> bool {
        let mut next = self.settings.clone();
        next.large_image_key = key.to_owned();
        self.apply(store, next)
    }

    pub fn set_small_image_key(&mut self, store: &mut dyn DiscordSettingsStore, key: &str) -> bool {
        let mut next = self.settings.clone();
        next.small_image_key = key.to_owned();
        self.apply(store, next)
    }

    pub fn set_playing_details(
        &mut self,
        store: &mut dyn DiscordSettingsStore,
        text: &str,
    ) -> bool {
        let mut next = self.settings.clone();
        next.playing.details = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_playing_state(&mut self, store: &mut dyn DiscordSettingsStore, text: &str) -> bool {
        let mut next = self.settings.clone();
        next.playing.state = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_playing_large_text(
        &mut self,
        store: &mut dyn DiscordSettingsStore,
        text: &str,
    ) -> bool {
        let mut next = self.settings.clone();
        next.playing.large_image_text = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_paused_details(&mut self, store: &mut dyn DiscordSettingsStore, text: &str) -> bool {
        let mut next = self.settings.clone();
        next.paused.details = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_paused_state(&mut self, store: &mut dyn DiscordSettingsStore, text: &str) -> bool {
        let mut next = self.settings.clone();
        next.paused.state = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_paused_large_text(
        &mut self,
        store: &mut dyn DiscordSettingsStore,
        text: &str,
    ) -> bool {
        let mut next = self.settings.clone();
        next.paused.large_image_text = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_paused_small_text(
        &mut self,
        store: &mut dyn DiscordSettingsStore,
        text: &str,
    ) -> bool {
        let mut next = self.settings.clone();
        next.paused.small_image_text = text.to_owned();
        self.apply(store, next)
    }

    pub fn set_show_cover_art(&mut self, store: &mut dyn DiscordSettingsStore, show: bool) -> bool {
        let mut next = self.settings.clone();
        next.show_cover_art = show;
        self.apply(store, next)
    }

    pub fn set_show_timer(&mut self, store: &mut dyn DiscordSettingsStore, show: bool) -> bool {
        let mut next = self.settings.clone();
        next.show_timer = show;
        self.apply(store, next)
    }

    pub fn set_timer(&mut self, store: &mut dyn DiscordSettingsStore, timer: i32) -> bool {
        let mut next = self.settings.clone();
        next.timer = timer_from_int(timer);
        self.apply(store, next)
    }

    pub fn set_status_display(
        &mut self,
        store: &mut dyn DiscordSettingsStore,
        status_display: i32,
    ) -> bool {
        let mut next = self.settings.clone();
        next.status_text = status_display_from_int(status_display);
        self.apply(store, next)
    }

    /// Set the texts, the image keys, and the timer options to their defaults. Keep the switch and the application ID.
    pub fn reset_to_defaults(&mut self, store: &mut dyn DiscordSettingsStore) -> bool {
        let next = PresenceSettings {
            enabled: self.settings.enabled,
            application_id: self.settings.application_id.clone(),
            ..PresenceSettings::default()
        };
        self.apply(store, next)
    }

    fn apply(&mut self, store: &mut dyn DiscordSettingsStore, next: PresenceSettings) -> bool {
        if next == self.settings {
            return false;
        }
        self.settings = next;
        self.store(store);
        true
    }
}

/// Render a preview of `text` for the settings page.
///
/// Use `loaded_track` with `current_speed` first.
/// Otherwise use `library_song` with speed `1.0`.
/// Without a song, keep the placeholders in the text.
pub fn preview(
    text: &str,
    loaded_track: Option<&TrackInfo>,
    library_song: Option<&TrackInfo>,
    current_speed: f64,
) -> String {
    if let Some(track) = loaded_track {
        return render_field(text, track, current_speed).unwrap_or_default();
    }
    if let Some(track) = library_song {
        return render_field(text, track, 1.0).unwrap_or_default();
    }
    fit_field_text(text).unwrap_or_default()
}

fn quantized_speed(speed: f64) -> f64 {
    (speed * 100.0).round() / 100.0
}

/// Compare two optional songs by their ID and Discord track fields.
/// Ignore ReplayGain float fields because unset NaN values do not equal themselves.
fn same_song_for_discord(left: Option<&Song>, right: Option<&Song>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => a.id == b.id && track_from_song(a) == track_from_song(b),
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct MirrorState {
    song: Option<Song>,
    current_entry_id: u64,
    duration_ms: i64,
    playing: bool,
    position_ms: i64,
    player_speed: f64,
    engine_speed: f64,
    cover_art_url: Option<String>,
}

impl Default for MirrorState {
    fn default() -> Self {
        Self {
            song: None,
            current_entry_id: 0,
            duration_ms: 0,
            playing: false,
            position_ms: 0,
            player_speed: 1.0,
            engine_speed: 1.0,
            cover_art_url: None,
        }
    }
}

/// Mirror the playback state from `PlayerState` updates and discrete events for `PresenceObserver`.
pub struct DiscordPlaybackMirror {
    state: Mutex<MirrorState>,
    events: mpsc::UnboundedSender<PlaybackEvent>,
}

impl DiscordPlaybackMirror {
    /// Create a mirror that sends observer events on `events`.
    pub fn new(events: mpsc::UnboundedSender<PlaybackEvent>) -> Self {
        Self {
            state: Mutex::new(MirrorState::default()),
            events,
        }
    }

    /// Create a shared mirror and its observer event receiver.
    pub fn channel() -> (std::sync::Arc<Self>, mpsc::UnboundedReceiver<PlaybackEvent>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (std::sync::Arc::new(Self::new(tx)), rx)
    }

    /// Return the song that the playback holds now, with the real duration when known.
    pub fn loaded_track(&self) -> Option<TrackInfo> {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let song = guard.song.as_ref()?;
        let mut track = track_from_song(song);
        if guard.duration_ms > 0 {
            track.duration_ms = guard.duration_ms;
        }
        Some(track)
    }

    /// Return the engine speed with two decimals.
    pub fn current_speed(&self) -> f64 {
        quantized_speed(self.engine_speed())
    }

    /// Update the mirror from a `PlayerState` snapshot.
    ///
    /// Emit observer events for changed fields and return true when the preview inputs changed.
    pub fn apply_player_state(&self, player: &PlayerState) -> bool {
        let mut to_send = Vec::new();
        let mut preview_changed = false;
        {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let song_changed = guard.current_entry_id != player.current_entry_id
                || !same_song_for_discord(guard.song.as_ref(), player.song.as_ref());
            let playing_changed = guard.playing != player.playing;
            let duration_changed = guard.duration_ms != player.duration_ms;

            guard.song = player.song.clone();
            guard.current_entry_id = player.current_entry_id;
            guard.duration_ms = player.duration_ms;
            guard.playing = player.playing;
            guard.position_ms = player.position_ms;

            if song_changed {
                guard.cover_art_url = None;
                to_send.push(PlaybackEvent::CurrentSongChanged);
                preview_changed = true;
            }
            if duration_changed {
                to_send.push(PlaybackEvent::DurationChanged);
                preview_changed = true;
            }
            if playing_changed {
                to_send.push(PlaybackEvent::PlayingChanged);
            }
            if player.speed > 0.0 && !player.speed_locked && player.speed != guard.player_speed {
                guard.player_speed = player.speed;
                if guard.engine_speed != player.speed {
                    guard.engine_speed = player.speed;
                    to_send.push(PlaybackEvent::EngineSpeedChanged(player.speed));
                    preview_changed = true;
                }
            }
        }
        for event in to_send {
            let _ = self.events.send(event);
        }
        preview_changed
    }

    /// Apply one discrete playback event and forward it to the observer.
    ///
    /// Return true when the preview inputs changed.
    pub fn apply_event(&self, event: PlaybackEvent) -> bool {
        let mut preview_changed = false;
        match event {
            PlaybackEvent::CurrentSongChanged | PlaybackEvent::DurationChanged => {
                preview_changed = true;
            }
            PlaybackEvent::EngineSpeedChanged(speed) if speed > 0.0 => {
                let mut guard = self
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if guard.engine_speed != speed {
                    guard.engine_speed = speed;
                    preview_changed = true;
                }
            }
            PlaybackEvent::PlayBegan
            | PlaybackEvent::PlayEnded
            | PlaybackEvent::PlayingChanged
            | PlaybackEvent::Seeked
            | PlaybackEvent::CoverArtChanged
            | PlaybackEvent::EngineSpeedChanged(_) => {}
        }
        let _ = self.events.send(event);
        preview_changed
    }

    /// Update the resolved album cover art URL for the current song and notify the observer when it changes.
    pub fn set_cover_art_url(&self, url: Option<String>) {
        let changed = {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.cover_art_url == url {
                false
            } else {
                guard.cover_art_url = url;
                true
            }
        };
        if changed {
            let _ = self.events.send(PlaybackEvent::CoverArtChanged);
        }
    }
}

impl PlaybackSource for DiscordPlaybackMirror {
    fn current_song(&self) -> Option<Song> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .song
            .clone()
    }

    fn duration_ms(&self) -> i64 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .duration_ms
    }

    fn is_playing(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .playing
    }

    fn position_ms(&self) -> i64 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .position_ms
    }

    fn engine_speed(&self) -> f64 {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .engine_speed
    }

    fn cover_art_url(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cover_art_url
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const VALID_ID: &str = "700000000000000001";

    #[derive(Default)]
    struct MemoryStore {
        values: HashMap<String, String>,
        syncs: usize,
    }

    impl DiscordSettingsStore for MemoryStore {
        fn read_bool(&self, key: &str, default: bool) -> bool {
            self.values.get(key).map_or(default, |text| text == "true")
        }

        fn read_int(&self, key: &str, default: i32) -> i32 {
            self.values
                .get(key)
                .and_then(|text| text.parse().ok())
                .unwrap_or(default)
        }

        fn read_text(&self, key: &str, default: &str) -> String {
            self.values
                .get(key)
                .cloned()
                .unwrap_or_else(|| default.to_owned())
        }

        fn write_bool(&mut self, key: &str, value: bool) {
            self.values.insert(key.to_owned(), value.to_string());
        }

        fn write_int(&mut self, key: &str, value: i32) {
            self.values.insert(key.to_owned(), value.to_string());
        }

        fn write_text(&mut self, key: &str, value: &str) {
            self.values.insert(key.to_owned(), value.to_owned());
        }

        fn sync(&mut self) {
            self.syncs += 1;
        }
    }

    fn make_song(number: i32) -> Song {
        Song {
            id: format!("s{number}"),
            title: format!("Song {number}"),
            artist_name: format!("Artist {number}"),
            album_name: format!("Album {number}"),
            genre: format!("Genre {number}"),
            year: 2000 + number,
            track_number: number,
            duration_ms: 61_000,
            ..Song::default()
        }
    }

    fn fresh() -> (Discord, MemoryStore) {
        let store = MemoryStore::default();
        (Discord::load(&store), store)
    }

    #[test]
    fn defaults_are_off_and_empty() {
        let (discord, _) = fresh();
        assert!(!discord.enabled());
        assert!(!discord.can_enable());
        assert!(discord.application_id().is_empty());
        assert_eq!(discord.large_image_key(), "flutterplay");
        assert!(discord.small_image_key().is_empty());
        assert_eq!(discord.playing_details(), "{title}");
        assert_eq!(discord.playing_state(), "{artist}");
        assert_eq!(discord.playing_large_text(), "{album}");
        assert_eq!(discord.paused_details(), "{title}");
        assert_eq!(discord.paused_state(), "Paused \u{00B7} {artist}");
        assert_eq!(discord.paused_large_text(), "{album}");
        assert_eq!(discord.paused_small_text(), "Paused");
        assert!(discord.show_cover_art());
        assert!(discord.show_timer());
        assert_eq!(discord.timer(), 0);
        assert_eq!(discord.status_display(), 0);
    }

    #[test]
    fn the_switch_needs_a_valid_id() {
        let (mut discord, mut store) = fresh();
        assert!(!discord.set_enabled(&mut store, true));
        assert!(!discord.enabled());

        assert!(discord.set_application_id(&mut store, "not a number"));
        assert!(!discord.set_enabled(&mut store, true));
        assert!(!discord.enabled());

        assert!(discord.set_application_id(&mut store, &format!("  {VALID_ID}  ")));
        assert_eq!(discord.application_id(), VALID_ID);
        assert!(discord.can_enable());
        assert!(discord.set_enabled(&mut store, true));
        assert!(discord.enabled());

        // An ID that is not valid switches the feature off.
        assert!(discord.set_application_id(&mut store, "12"));
        assert!(!discord.enabled());
    }

    #[test]
    fn settings_are_stored_and_read() {
        let mut store = MemoryStore::default();
        {
            let mut discord = Discord::load(&store);
            discord.set_application_id(&mut store, VALID_ID);
            discord.set_enabled(&mut store, true);
            discord.set_large_image_key(&mut store, "logo");
            discord.set_small_image_key(&mut store, "pause");
            discord.set_playing_details(&mut store, "D {title}");
            discord.set_playing_state(&mut store, "S {artist}");
            discord.set_playing_large_text(&mut store, "L {album}");
            discord.set_paused_details(&mut store, "PD");
            discord.set_paused_state(&mut store, "PS");
            discord.set_paused_large_text(&mut store, "PL");
            discord.set_paused_small_text(&mut store, "PM");
            discord.set_show_cover_art(&mut store, false);
            discord.set_show_timer(&mut store, false);
            discord.set_timer(&mut store, 2);
            discord.set_status_display(&mut store, 2);
        }
        let reloaded = Discord::load(&store);
        assert!(reloaded.enabled());
        assert_eq!(reloaded.application_id(), VALID_ID);
        assert_eq!(reloaded.large_image_key(), "logo");
        assert_eq!(reloaded.small_image_key(), "pause");
        assert_eq!(reloaded.playing_details(), "D {title}");
        assert_eq!(reloaded.playing_state(), "S {artist}");
        assert_eq!(reloaded.playing_large_text(), "L {album}");
        assert_eq!(reloaded.paused_details(), "PD");
        assert_eq!(reloaded.paused_state(), "PS");
        assert_eq!(reloaded.paused_large_text(), "PL");
        assert_eq!(reloaded.paused_small_text(), "PM");
        assert!(!reloaded.show_cover_art());
        assert!(!reloaded.show_timer());
        assert_eq!(reloaded.timer(), 2);
        assert_eq!(reloaded.status_display(), 2);
        assert_eq!(store.values.len(), 15);
        assert!(store.syncs >= 15);
    }

    #[test]
    fn a_file_with_the_switch_on_and_no_id_stays_off() {
        let mut store = MemoryStore::default();
        store.write_bool(ENABLED_KEY, true);
        store.sync();
        let discord = Discord::load(&store);
        assert!(!discord.enabled());
    }

    #[test]
    fn values_outside_the_range_are_cut() {
        let (mut discord, mut store) = fresh();
        discord.set_timer(&mut store, 99);
        assert_eq!(discord.timer(), 2);
        discord.set_timer(&mut store, -3);
        assert_eq!(discord.timer(), 0);
        discord.set_status_display(&mut store, 17);
        assert_eq!(discord.status_display(), 2);
        discord.set_status_display(&mut store, -5);
        assert_eq!(discord.status_display(), 0);

        // The load also cuts stored values that are outside the range.
        store.write_int(TIMER_KEY, 99);
        store.write_int(STATUS_DISPLAY_KEY, -8);
        let reloaded = Discord::load(&store);
        assert_eq!(reloaded.timer(), 2);
        assert_eq!(reloaded.status_display(), 0);
    }

    #[test]
    fn preview_keeps_the_placeholders_without_any_song() {
        assert_eq!(
            preview("{title} - {artist}", None, None, 1.0),
            "{title} - {artist}"
        );
        assert_eq!(preview("{unknown}", None, None, 1.0), "{unknown}");
        assert!(preview("  ", None, None, 1.0).is_empty());
        let long_text = "x".repeat(300);
        assert_eq!(
            preview(&long_text, None, None, 1.0).encode_utf16().count(),
            128
        );
    }

    #[test]
    fn preview_uses_the_loaded_song_and_falls_back_to_library_song() {
        let (mirror, mut rx) = DiscordPlaybackMirror::channel();
        let changed = mirror.apply_player_state(&PlayerState {
            song: Some(make_song(1)),
            current_entry_id: 1,
            duration_ms: 61_000,
            ..PlayerState::default()
        });
        assert!(changed);
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::CurrentSongChanged));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::DurationChanged));
        assert!(rx.try_recv().is_err());

        let text = "{title} / {artist} / {album} / {year} / {track} / {genre}";
        let loaded = mirror.loaded_track();
        assert_eq!(
            preview(text, loaded.as_ref(), None, mirror.current_speed()),
            "Song 1 / Artist 1 / Album 1 / 2001 / 1 / Genre 1"
        );

        // The preview follows the song.
        let changed = mirror.apply_player_state(&PlayerState {
            song: Some(make_song(2)),
            current_entry_id: 2,
            duration_ms: 61_000,
            ..PlayerState::default()
        });
        assert!(changed);
        let loaded = mirror.loaded_track();
        assert_eq!(
            preview("{title}", loaded.as_ref(), None, mirror.current_speed()),
            "Song 2"
        );

        // Without a loaded song, the preview uses the library song at speed 1.0.
        let library_track = track_from_song(&make_song(3));
        assert_eq!(
            preview("{title} {speed}", None, Some(&library_track), 1.5),
            "Song 3 1x"
        );
    }

    #[test]
    fn preview_uses_the_duration_and_speed_of_the_song() {
        let (mirror, _rx) = DiscordPlaybackMirror::channel();
        mirror.apply_player_state(&PlayerState {
            song: Some(make_song(1)),
            current_entry_id: 1,
            duration_ms: 61_000,
            speed: 1.0,
            ..PlayerState::default()
        });
        let loaded = mirror.loaded_track();
        assert_eq!(
            preview("{duration}", loaded.as_ref(), None, mirror.current_speed()),
            "1:01"
        );
        assert_eq!(
            preview("{speed}", loaded.as_ref(), None, mirror.current_speed()),
            "1x"
        );

        assert!(mirror.apply_event(PlaybackEvent::EngineSpeedChanged(1.5)));
        assert_eq!(
            preview("{speed}", loaded.as_ref(), None, mirror.current_speed()),
            "1.5x"
        );
    }

    #[test]
    fn reset_keeps_the_id_and_the_switch() {
        let (mut discord, mut store) = fresh();
        discord.set_application_id(&mut store, VALID_ID);
        discord.set_enabled(&mut store, true);
        discord.set_playing_details(&mut store, "x");
        discord.set_large_image_key(&mut store, "other");
        discord.set_show_cover_art(&mut store, false);
        discord.set_show_timer(&mut store, false);

        assert!(discord.reset_to_defaults(&mut store));
        assert_eq!(discord.playing_details(), "{title}");
        assert_eq!(discord.large_image_key(), "flutterplay");
        assert!(discord.show_cover_art());
        assert!(discord.show_timer());
        assert_eq!(discord.application_id(), VALID_ID);
        assert!(discord.enabled());
        // A second reset changes nothing.
        assert!(!discord.reset_to_defaults(&mut store));
    }

    #[test]
    fn mirror_implements_playback_source_and_forwards_events() {
        let (mirror, mut rx) = DiscordPlaybackMirror::channel();
        let song = make_song(4);
        assert!(mirror.apply_player_state(&PlayerState {
            song: Some(song.clone()),
            current_entry_id: 10,
            duration_ms: 90_000,
            playing: true,
            position_ms: 12_500,
            speed: 1.25,
            ..PlayerState::default()
        }));

        assert_eq!(
            mirror.current_song().as_ref().map(|s| &s.id),
            Some(&song.id)
        );
        assert_eq!(mirror.duration_ms(), 90_000);
        assert!(mirror.is_playing());
        assert_eq!(mirror.position_ms(), 12_500);
        assert_eq!(mirror.engine_speed(), 1.25);

        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::CurrentSongChanged));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::DurationChanged));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::PlayingChanged));
        assert_eq!(
            rx.try_recv().ok(),
            Some(PlaybackEvent::EngineSpeedChanged(1.25))
        );

        // A position tick alone does not send events or change preview.
        assert!(!mirror.apply_player_state(&PlayerState {
            song: Some(song),
            current_entry_id: 10,
            duration_ms: 90_000,
            playing: true,
            position_ms: 13_000,
            speed: 1.25,
            ..PlayerState::default()
        }));
        assert_eq!(mirror.position_ms(), 13_000);
        assert!(rx.try_recv().is_err());

        // Discrete events go through to the receiver.
        assert!(!mirror.apply_event(PlaybackEvent::PlayBegan));
        assert!(!mirror.apply_event(PlaybackEvent::Seeked));
        assert!(!mirror.apply_event(PlaybackEvent::PlayEnded));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::PlayBegan));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::Seeked));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::PlayEnded));
    }

    #[test]
    fn mirror_cover_art_url_emits_event_on_change_and_clears_on_song_change() {
        let (mirror, mut rx) = DiscordPlaybackMirror::channel();
        mirror.apply_player_state(&PlayerState {
            song: Some(make_song(1)),
            current_entry_id: 1,
            ..PlayerState::default()
        });
        while rx.try_recv().is_ok() {}

        let url = "https://coverartarchive.org/release-group/b1392450-e666-3926-a536-22c65f834433/front-500".to_owned();
        mirror.set_cover_art_url(Some(url.clone()));
        assert_eq!(mirror.cover_art_url().as_deref(), Some(url.as_str()));
        assert_eq!(rx.try_recv().ok(), Some(PlaybackEvent::CoverArtChanged));

        // Setting the same URL again is a no-op.
        mirror.set_cover_art_url(Some(url));
        assert!(rx.try_recv().is_err());

        // Switching songs clears the previous cover art URL.
        mirror.apply_player_state(&PlayerState {
            song: Some(make_song(2)),
            current_entry_id: 2,
            ..PlayerState::default()
        });
        assert!(mirror.cover_art_url().is_none());
    }
}
