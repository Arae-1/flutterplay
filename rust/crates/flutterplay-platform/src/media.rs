// SPDX-License-Identifier: GPL-3.0-or-later
//! Media session and MPRIS control trait and plain types.

use std::sync::Arc;

/// Playback status reported to system media controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaPlaybackState {
    #[default]
    Stopped,
    Paused,
    Playing,
}

/// Repeat mode reported to system media controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaRepeatMode {
    #[default]
    None,
    Track,
    Playlist,
}

/// Track metadata shown by system media controls.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaMetadata {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    /// Path of a cover file on disk. The platform shows the cover only when the file exists.
    pub cover_path: Option<String>,
    /// Track number on the disc. Zero means unknown.
    pub track_number: u32,
    /// Disc number. Zero means unknown.
    pub disc_number: u32,
    /// Genre. An empty text means unknown.
    pub genre: String,
    /// Rating from 0 to 5. Zero means no rating.
    pub rating: u8,
}

/// Snapshot of player state pushed to system media controls.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaState {
    pub playback: MediaPlaybackState,
    pub repeat: MediaRepeatMode,
    pub shuffle: bool,
    pub volume: f64,
    pub rate: f64,
    pub min_rate: f64,
    pub max_rate: f64,
    pub position_us: i64,
    pub can_go_next: bool,
    pub can_go_previous: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_seek: bool,
    pub metadata: Option<MediaMetadata>,
}

/// Command sent from system media controls to the core.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    SeekOffsetUs(i64),
    SetPosition { track_id: String, position_us: i64 },
    SetRepeat(MediaRepeatMode),
    SetShuffle(bool),
    SetVolume(f64),
    SetRate(f64),
    Raise,
    Quit,
}

/// Platform media session interface (MPRIS on desktop, MediaSession on Android).
pub trait MediaControls: Send + Sync {
    fn update(&self, state: MediaState);
    fn seeked(&self, position_us: i64);
    fn set_command_handler(&self, handler: Option<Arc<dyn Fn(MediaCommand) + Send + Sync>>);
}
