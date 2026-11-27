//! The non-Qt and non-D-Bus logic of `Mpris`. It is the Rust port of the rules of the C++
//! class `Mpris` (`src/ui/glue/mpris.cpp`).
//!
//! The state follows `PlayerState` and the cover file path of the current song. It builds
//! `flutterplay_platform::MediaState` and maps `flutterplay_platform::MediaCommand` to `MprisAction`.

use flutterplay_core::{Command, PlayerState, Update};
use flutterplay_platform::{
    MediaCommand, MediaMetadata, MediaPlaybackState, MediaRepeatMode, MediaState,
};
use flutterplay_queue::RepeatMode;

use crate::dispatcher::Delta;
use crate::playback_controller::{MAX_SPEED, MIN_SPEED, clamp_speed};

/// The side in pixels of the cover file that MPRIS requests from the cache.
pub const COVER_SIZE: i32 = 512;
/// The lowest playback speed that MPRIS announces when the group does not lock the speed.
pub const MIN_RATE: f64 = MIN_SPEED;
/// The highest playback speed that MPRIS announces when the group does not lock the speed.
pub const MAX_RATE: f64 = MAX_SPEED;
/// The maximum rating value on the server.
const MAX_RATING: i32 = 5;

/// An action that a command from MPRIS produces.
#[derive(Debug, Clone, PartialEq)]
pub enum MprisAction {
    Raise,
    Quit,
    Core(Command),
}

/// The result of a player state update on `MprisLink`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MprisStep {
    /// True when the caller must push a new `MediaState` to the platform service.
    pub state_changed: bool,
    /// A cover art key to request from the cache at `COVER_SIZE`, if a new cover is necessary.
    pub fetch_cover: Option<String>,
}

/// A delta of `Update::Player` for the dispatcher mailbox. The newer state replaces the older one.
#[derive(Debug, Clone, PartialEq)]
pub struct MprisDelta(pub PlayerState);

impl Delta for MprisDelta {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

/// Keep only `Update::Player` updates for `MprisLink`.
pub fn mpris_delta(update: &Update) -> Option<MprisDelta> {
    match update {
        Update::Player(state) => Some(MprisDelta(state.clone())),
        _ => None,
    }
}

/// Return the initial `PlayerState` that matches the C++ defaults before the first core update.
pub fn initial_player_state() -> PlayerState {
    PlayerState {
        volume: 100,
        speed: 1.0,
        ..PlayerState::default()
    }
}

/// Build `MediaState` from `PlayerState` and an optional cover file path on disk.
pub fn build_media_state(state: &PlayerState, cover_path: Option<&str>) -> MediaState {
    let has_song = state.song.is_some();
    let playback = if !has_song {
        MediaPlaybackState::Stopped
    } else if state.playing {
        MediaPlaybackState::Playing
    } else if state.position_ms > 0 {
        // The controller goes to position 0 on stop, so a positive position means paused.
        MediaPlaybackState::Paused
    } else {
        MediaPlaybackState::Stopped
    };

    let repeat = match state.repeat {
        RepeatMode::Off => MediaRepeatMode::None,
        RepeatMode::One => MediaRepeatMode::Track,
        RepeatMode::All => MediaRepeatMode::Playlist,
    };

    let (rate, min_rate, max_rate) = if state.speed_locked {
        (1.0, 1.0, 1.0)
    } else {
        (state.speed, MIN_RATE, MAX_RATE)
    };

    let cover_path = cover_path.filter(|p| !p.is_empty()).map(str::to_owned);
    let metadata = state.song.as_ref().map(|song| MediaMetadata {
        track_id: state.current_entry_id.to_string(),
        title: song.title.clone(),
        artist: song.artist_name.clone(),
        album: song.album_name.clone(),
        duration_ms: u64::try_from(state.duration_ms).unwrap_or(0),
        cover_path,
        track_number: u32::try_from(song.track_number).unwrap_or(0),
        disc_number: u32::try_from(song.disc_number).unwrap_or(0),
        genre: song.genre.clone(),
        rating: u8::try_from(song.rating.clamp(0, MAX_RATING)).unwrap_or(0),
    });

    MediaState {
        playback,
        repeat,
        shuffle: state.shuffle,
        volume: f64::from(state.volume) / 100.0,
        rate,
        min_rate,
        max_rate,
        position_us: state.position_ms.saturating_mul(1000),
        can_go_next: state.has_next,
        // Previous restarts a song that played for some time, so it works for each song.
        can_go_previous: has_song,
        can_play: has_song,
        can_pause: has_song,
        can_seek: has_song,
        metadata,
    }
}

/// Map `MediaCommand` to `MprisAction` with the current `PlayerState`.
pub fn map_command(state: &PlayerState, command: MediaCommand) -> Option<MprisAction> {
    let can_seek = state.song.is_some();
    match command {
        MediaCommand::Raise => Some(MprisAction::Raise),
        MediaCommand::Quit => Some(MprisAction::Quit),
        MediaCommand::Play => Some(MprisAction::Core(Command::Resume)),
        MediaCommand::Pause => Some(MprisAction::Core(Command::Pause)),
        MediaCommand::PlayPause => Some(MprisAction::Core(Command::TogglePlayPause)),
        MediaCommand::Stop => Some(MprisAction::Core(Command::Stop)),
        MediaCommand::Next => Some(MprisAction::Core(Command::Next)),
        MediaCommand::Previous => Some(MprisAction::Core(Command::Previous)),
        MediaCommand::SeekOffsetUs(offset_us) => {
            if !can_seek {
                return None;
            }
            let target_ms = state.position_ms.saturating_add(offset_us / 1000);
            if state.duration_ms > 0 && target_ms > state.duration_ms {
                return Some(MprisAction::Core(Command::Next));
            }
            Some(MprisAction::Core(Command::Seek {
                position_ms: target_ms.max(0),
            }))
        }
        MediaCommand::SetPosition {
            track_id,
            position_us,
        } => {
            if !can_seek || track_id != state.current_entry_id.to_string() {
                return None;
            }
            let length_us = state.duration_ms.saturating_mul(1000);
            if position_us < 0 || position_us > length_us {
                return None;
            }
            Some(MprisAction::Core(Command::Seek {
                position_ms: position_us / 1000,
            }))
        }
        MediaCommand::SetRepeat(mode) => {
            let repeat = match mode {
                MediaRepeatMode::None => RepeatMode::Off,
                MediaRepeatMode::Track => RepeatMode::One,
                MediaRepeatMode::Playlist => RepeatMode::All,
            };
            Some(MprisAction::Core(Command::SetRepeat(repeat)))
        }
        MediaCommand::SetShuffle(shuffle) => Some(MprisAction::Core(Command::SetShuffle(shuffle))),
        MediaCommand::SetVolume(volume) => {
            if !volume.is_finite() {
                return None;
            }
            let percent = (volume.clamp(0.0, 1.0) * 100.0).round() as i32;
            Some(MprisAction::Core(Command::SetVolume(percent)))
        }
        MediaCommand::SetRate(rate) => {
            if state.speed_locked || !rate.is_finite() {
                return None;
            }
            Some(MprisAction::Core(Command::SetSpeed(clamp_speed(rate))))
        }
    }
}

/// State tracker for MPRIS synchronization between the core and the platform service.
#[derive(Debug, Clone, PartialEq)]
pub struct MprisLink {
    player: PlayerState,
    cover_key: Option<String>,
    cover_path: Option<String>,
    requested_cover_key: Option<String>,
    last_media: MediaState,
}

impl Default for MprisLink {
    fn default() -> Self {
        Self::new()
    }
}

impl MprisLink {
    /// Create a link with the default initial player state.
    pub fn new() -> Self {
        Self::from_player(initial_player_state())
    }

    /// Create a link from an explicit initial player state.
    pub fn from_player(player: PlayerState) -> Self {
        let cover_key = current_cover_key(&player);
        let last_media = build_media_state(&player, None);
        Self {
            player,
            cover_key,
            cover_path: None,
            requested_cover_key: None,
            last_media,
        }
    }

    /// Return the latest `PlayerState`.
    pub fn player(&self) -> &PlayerState {
        &self.player
    }

    /// Return the current song cover key, if any.
    pub fn cover_key(&self) -> Option<&str> {
        self.cover_key.as_deref()
    }

    /// Return the current cover file path, if known.
    pub fn cover_path(&self) -> Option<&str> {
        self.cover_path.as_deref()
    }

    /// Return the current `MediaState` snapshot.
    pub fn media_state(&self) -> MediaState {
        build_media_state(&self.player, self.cover_path.as_deref())
    }

    /// Request the current cover key if it is non-empty, has no path, and was not requested yet.
    pub fn pending_cover_request(&mut self) -> Option<String> {
        let key = self.cover_key.as_ref()?;
        if self.cover_path.is_some() || self.requested_cover_key.as_deref() == Some(key.as_str()) {
            return None;
        }
        self.requested_cover_key = Some(key.clone());
        Some(key.clone())
    }

    /// Apply a new `PlayerState` and report if `MediaState` changed or if a cover fetch is needed.
    pub fn update_player(&mut self, state: PlayerState) -> MprisStep {
        let new_key = current_cover_key(&state);
        if new_key != self.cover_key {
            self.cover_key = new_key;
            self.cover_path = None;
        }
        let was_paused_position_change =
            !state.playing && state.position_ms != self.player.position_ms;
        self.player = state;

        let fetch_cover = self.pending_cover_request();
        let next_media = self.media_state();
        let state_changed =
            non_position_changed(&self.last_media, &next_media) || was_paused_position_change;
        self.last_media = next_media;

        MprisStep {
            state_changed,
            fetch_cover,
        }
    }

    /// Record a cover lookup or download result for `key`.
    /// Return true when the current metadata gained or changed its cover path.
    pub fn set_cover_path(&mut self, key: &str, path: Option<String>) -> bool {
        if self.cover_key.as_deref() != Some(key) {
            return false;
        }
        let clean = path.filter(|p| !p.is_empty());
        match clean {
            Some(p) => {
                if self.cover_path.as_deref() == Some(p.as_str()) {
                    return false;
                }
                self.cover_path = Some(p);
                self.last_media = self.media_state();
                true
            }
            None => {
                // Allow a future song change to ask the cache again.
                self.requested_cover_key = None;
                false
            }
        }
    }

    /// Map a platform `MediaCommand` into an `MprisAction` using the current state.
    pub fn handle_command(&self, command: MediaCommand) -> Option<MprisAction> {
        map_command(&self.player, command)
    }
}

fn current_cover_key(state: &PlayerState) -> Option<String> {
    state
        .song
        .as_ref()
        .map(|song| song.cover_art_key())
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

fn non_position_changed(old: &MediaState, new: &MediaState) -> bool {
    let mut old_cmp = old.clone();
    let mut new_cmp = new.clone();
    old_cmp.position_us = 0;
    new_cmp.position_us = 0;
    old_cmp != new_cmp
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_types::Song;

    fn song(id: &str, title: &str) -> Song {
        Song {
            id: id.to_owned(),
            title: title.to_owned(),
            duration_ms: 20_000,
            ..Song::default()
        }
    }

    fn player_with_song(entry_id: u64, song: Song) -> PlayerState {
        PlayerState {
            song: Some(song),
            current_entry_id: entry_id,
            queue_index: Some(0),
            duration_ms: 20_000,
            volume: 100,
            speed: 1.0,
            ..PlayerState::default()
        }
    }

    #[test]
    fn initial_state_has_default_rates_and_no_song() {
        let link = MprisLink::new();
        let media = link.media_state();
        assert_eq!(media.rate, 1.0);
        assert_eq!(media.min_rate, 0.25);
        assert_eq!(media.max_rate, 4.0);
        assert_eq!(media.volume, 1.0);
        assert_eq!(media.playback, MediaPlaybackState::Stopped);
        assert_eq!(media.metadata, None);
        assert!(!media.can_play);
        assert!(!media.can_pause);
        assert!(!media.can_seek);
        assert!(!media.can_go_next);
        assert!(!media.can_go_previous);
    }

    #[test]
    fn raise_and_quit_reach_the_application() {
        let link = MprisLink::new();
        assert_eq!(
            link.handle_command(MediaCommand::Raise),
            Some(MprisAction::Raise)
        );
        assert_eq!(
            link.handle_command(MediaCommand::Quit),
            Some(MprisAction::Quit)
        );
    }

    #[test]
    fn no_song_gives_empty_metadata_and_stopped_flags() {
        let media = build_media_state(&initial_player_state(), None);
        assert_eq!(media.metadata, None);
        assert_eq!(media.playback, MediaPlaybackState::Stopped);
        assert!(!media.can_play);
        assert!(!media.can_seek);
        assert!(!media.can_go_next);
        assert!(!media.can_go_previous);
    }

    #[test]
    fn the_metadata_holds_the_fields_of_the_song() {
        let mut first = song("a", "First");
        first.album_name = "An album".to_owned();
        first.artist_name = "An artist".to_owned();
        first.track_number = 3;
        first.disc_number = 2;
        first.genre = "Jazz".to_owned();
        first.rating = 4;

        let mut link = MprisLink::new();
        let step = link.update_player(player_with_song(11, first));
        assert!(step.state_changed);

        let meta = link.media_state().metadata.expect("metadata");
        assert_eq!(meta.track_id, "11");
        assert_eq!(meta.title, "First");
        assert_eq!(meta.album, "An album");
        assert_eq!(meta.artist, "An artist");
        assert_eq!(meta.track_number, 3);
        assert_eq!(meta.disc_number, 2);
        assert_eq!(meta.genre, "Jazz");
        assert_eq!(meta.rating, 4);
        assert_eq!(meta.duration_ms, 20_000);
        assert_eq!(meta.cover_path, None);

        // The next song has another track id.
        link.update_player(player_with_song(12, song("b", "Second")));
        let next_meta = link.media_state().metadata.expect("next metadata");
        assert_eq!(next_meta.title, "Second");
        assert_ne!(next_meta.track_id, meta.track_id);
    }

    #[test]
    fn a_song_twice_in_the_queue_has_two_track_ids() {
        let a = song("a", "First");
        let first = build_media_state(&player_with_song(101, a.clone()), None)
            .metadata
            .expect("first")
            .track_id;
        let second = build_media_state(&player_with_song(102, a), None)
            .metadata
            .expect("second")
            .track_id;
        assert_ne!(first, second);
    }

    #[test]
    fn the_playback_status_follows_the_player() {
        let mut state = player_with_song(1, song("a", "First"));
        assert_eq!(
            build_media_state(&state, None).playback,
            MediaPlaybackState::Stopped
        );
        assert!(build_media_state(&state, None).can_play);

        state.playing = true;
        assert_eq!(
            build_media_state(&state, None).playback,
            MediaPlaybackState::Playing
        );

        state.playing = false;
        state.position_ms = 400;
        assert_eq!(
            build_media_state(&state, None).playback,
            MediaPlaybackState::Paused
        );

        state.position_ms = 0;
        assert_eq!(
            build_media_state(&state, None).playback,
            MediaPlaybackState::Stopped
        );

        assert_eq!(
            map_command(&state, MediaCommand::Play),
            Some(MprisAction::Core(Command::Resume))
        );
        assert_eq!(
            map_command(&state, MediaCommand::Pause),
            Some(MprisAction::Core(Command::Pause))
        );
        assert_eq!(
            map_command(&state, MediaCommand::PlayPause),
            Some(MprisAction::Core(Command::TogglePlayPause))
        );
        assert_eq!(
            map_command(&state, MediaCommand::Stop),
            Some(MprisAction::Core(Command::Stop))
        );
    }

    #[test]
    fn next_and_previous_reach_the_controller() {
        let mut state = player_with_song(1, song("a", "First"));
        state.has_next = true;
        let media = build_media_state(&state, None);
        assert!(media.can_go_next);
        assert!(media.can_go_previous);

        assert_eq!(
            map_command(&state, MediaCommand::Next),
            Some(MprisAction::Core(Command::Next))
        );
        assert_eq!(
            map_command(&state, MediaCommand::Previous),
            Some(MprisAction::Core(Command::Previous))
        );

        state.has_next = false;
        assert!(!build_media_state(&state, None).can_go_next);
        assert!(build_media_state(&state, None).can_go_previous);
    }

    #[test]
    fn seek_and_set_position_use_the_logical_position() {
        let mut state = player_with_song(7, song("a", "First"));
        state.position_ms = 5_000;
        assert_eq!(build_media_state(&state, None).position_us, 5_000_000);

        assert_eq!(
            map_command(&state, MediaCommand::SeekOffsetUs(2_000_000)),
            Some(MprisAction::Core(Command::Seek { position_ms: 7_000 }))
        );
        // A seek before the start goes to the start.
        assert_eq!(
            map_command(&state, MediaCommand::SeekOffsetUs(-60_000_000)),
            Some(MprisAction::Core(Command::Seek { position_ms: 0 }))
        );
        assert_eq!(
            map_command(
                &state,
                MediaCommand::SetPosition {
                    track_id: "7".to_owned(),
                    position_us: 9_000_000,
                }
            ),
            Some(MprisAction::Core(Command::Seek { position_ms: 9_000 }))
        );

        // A wrong track id, a negative position, and a position after the end do nothing.
        assert_eq!(
            map_command(
                &state,
                MediaCommand::SetPosition {
                    track_id: "999".to_owned(),
                    position_us: 1_000_000,
                }
            ),
            None
        );
        assert_eq!(
            map_command(
                &state,
                MediaCommand::SetPosition {
                    track_id: "7".to_owned(),
                    position_us: -1,
                }
            ),
            None
        );
        assert_eq!(
            map_command(
                &state,
                MediaCommand::SetPosition {
                    track_id: "7".to_owned(),
                    position_us: 21_000_000,
                }
            ),
            None
        );

        // A seek past the end goes to the next song.
        assert_eq!(
            map_command(&state, MediaCommand::SeekOffsetUs(60_000_000)),
            Some(MprisAction::Core(Command::Next))
        );

        // No song disables seek commands.
        let empty = initial_player_state();
        assert_eq!(
            map_command(&empty, MediaCommand::SeekOffsetUs(1_000_000)),
            None
        );
        assert_eq!(
            map_command(
                &empty,
                MediaCommand::SetPosition {
                    track_id: "0".to_owned(),
                    position_us: 0,
                }
            ),
            None
        );
    }

    #[test]
    fn the_volume_works_both_ways() {
        let mut state = initial_player_state();
        assert_eq!(
            map_command(&state, MediaCommand::SetVolume(0.25)),
            Some(MprisAction::Core(Command::SetVolume(25)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetVolume(7.0)),
            Some(MprisAction::Core(Command::SetVolume(100)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetVolume(-1.0)),
            Some(MprisAction::Core(Command::SetVolume(0)))
        );
        assert_eq!(map_command(&state, MediaCommand::SetVolume(f64::NAN)), None);

        state.volume = 60;
        assert_eq!(build_media_state(&state, None).volume, 0.6);
    }

    #[test]
    fn the_rate_works_both_ways_within_the_limits() {
        let mut state = initial_player_state();
        assert_eq!(
            map_command(&state, MediaCommand::SetRate(1.5)),
            Some(MprisAction::Core(Command::SetSpeed(1.5)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetRate(9.0)),
            Some(MprisAction::Core(Command::SetSpeed(4.0)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetRate(0.0)),
            Some(MprisAction::Core(Command::SetSpeed(0.25)))
        );
        assert_eq!(map_command(&state, MediaCommand::SetRate(f64::NAN)), None);

        state.speed = 2.0;
        assert_eq!(build_media_state(&state, None).rate, 2.0);
    }

    #[test]
    fn a_group_locks_the_rate_to_the_normal_speed() {
        let mut state = initial_player_state();
        state.speed = 2.0;
        state.speed_locked = true;
        let media = build_media_state(&state, None);
        assert_eq!(media.rate, 1.0);
        assert_eq!(media.min_rate, 1.0);
        assert_eq!(media.max_rate, 1.0);
        assert_eq!(map_command(&state, MediaCommand::SetRate(3.0)), None);

        state.speed_locked = false;
        let unlocked = build_media_state(&state, None);
        assert_eq!(unlocked.rate, 2.0);
        assert_eq!(unlocked.min_rate, 0.25);
        assert_eq!(unlocked.max_rate, 4.0);
    }

    #[test]
    fn loop_status_and_shuffle_work_both_ways() {
        let mut state = initial_player_state();
        assert_eq!(
            map_command(&state, MediaCommand::SetRepeat(MediaRepeatMode::Track)),
            Some(MprisAction::Core(Command::SetRepeat(RepeatMode::One)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetRepeat(MediaRepeatMode::Playlist)),
            Some(MprisAction::Core(Command::SetRepeat(RepeatMode::All)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetRepeat(MediaRepeatMode::None)),
            Some(MprisAction::Core(Command::SetRepeat(RepeatMode::Off)))
        );
        assert_eq!(
            map_command(&state, MediaCommand::SetShuffle(true)),
            Some(MprisAction::Core(Command::SetShuffle(true)))
        );

        state.shuffle = true;
        state.repeat = RepeatMode::One;
        let media = build_media_state(&state, None);
        assert!(media.shuffle);
        assert_eq!(media.repeat, MediaRepeatMode::Track);

        state.repeat = RepeatMode::All;
        assert_eq!(
            build_media_state(&state, None).repeat,
            MediaRepeatMode::Playlist
        );
    }

    #[test]
    fn a_song_change_requests_the_cover_and_updates_metadata_when_it_arrives() {
        let mut first = song("a", "First");
        first.cover_art_id = "mf-cover1".to_owned();

        let mut link = MprisLink::new();
        let step = link.update_player(player_with_song(1, first.clone()));
        assert!(step.state_changed);
        assert_eq!(step.fetch_cover.as_deref(), Some("mf-cover1"));
        assert_eq!(
            link.media_state().metadata.as_ref().unwrap().cover_path,
            None
        );

        // A second update for the same song does not request the cover again.
        let mut playing = player_with_song(1, first);
        playing.playing = true;
        let second_step = link.update_player(playing);
        assert!(second_step.state_changed);
        assert_eq!(second_step.fetch_cover, None);

        // When the cover arrives for the current key, metadata gains its path.
        assert!(link.set_cover_path("mf-cover1", Some("/tmp/cover1.jpg".to_owned())));
        assert_eq!(
            link.media_state()
                .metadata
                .as_ref()
                .unwrap()
                .cover_path
                .as_deref(),
            Some("/tmp/cover1.jpg")
        );

        // A cover for another key is ignored.
        assert!(!link.set_cover_path("other-key", Some("/tmp/other.jpg".to_owned())));
        assert_eq!(
            link.media_state()
                .metadata
                .as_ref()
                .unwrap()
                .cover_path
                .as_deref(),
            Some("/tmp/cover1.jpg")
        );

        // Changing to a song whose cover fails lets a later change request it again.
        let mut second = song("b", "Second");
        second.cover_art_id = "mf-cover2".to_owned();
        let step2 = link.update_player(player_with_song(2, second.clone()));
        assert_eq!(step2.fetch_cover.as_deref(), Some("mf-cover2"));
        assert!(!link.set_cover_path("mf-cover2", None));

        // Same song again does not re-request until song changes, or next song change asks again.
        let mut third = song("c", "Third");
        third.cover_art_id = "mf-cover2".to_owned();
        let step3 = link.update_player(player_with_song(3, third));
        assert_eq!(step3.fetch_cover.as_deref(), Some("mf-cover2"));
    }

    #[test]
    fn position_updates_while_playing_do_not_mark_state_changed() {
        let mut link = MprisLink::new();
        let mut state = player_with_song(1, song("a", "First"));
        state.playing = true;
        assert!(link.update_player(state.clone()).state_changed);

        state.position_ms = 5_000;
        assert!(!link.update_player(state.clone()).state_changed);

        // While paused, a position change from 0 to >0 changes PlaybackStatus.
        state.playing = false;
        state.position_ms = 0;
        assert!(link.update_player(state.clone()).state_changed);
        state.position_ms = 100;
        assert!(link.update_player(state).state_changed);
    }

    #[test]
    fn dispatcher_delta_keeps_only_latest_player_state() {
        let first = player_with_song(1, song("a", "First"));
        let second = player_with_song(2, song("b", "Second"));
        let mut delta = mpris_delta(&Update::Player(first)).expect("player update");
        let newer = mpris_delta(&Update::Player(second)).expect("player update");
        delta.merge(newer);
        assert_eq!(delta.0.current_entry_id, 2);
        assert_eq!(delta.0.song.as_ref().map(|s| s.id.as_str()), Some("b"));
        assert!(mpris_delta(&Update::BookmarksChanged).is_none());
    }
}
