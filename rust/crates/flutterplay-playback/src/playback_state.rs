// SPDX-License-Identifier: GPL-3.0-or-later
//! User-visible playback state. The file matches `playbackstate.*` of the C++ code.

/// User-visible playback state of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

/// Return the state that the user sees.
///
/// - `file_loaded`: `true` when the player has a file that is ready to play.
/// - `loading`: `true` between the start of a file load and the end of the load.
/// - `paused`: the pause state of the player.
pub const fn derive_playback_state(
    file_loaded: bool,
    loading: bool,
    paused: bool,
) -> PlaybackState {
    if loading {
        return PlaybackState::Loading;
    }
    if !file_loaded {
        return PlaybackState::Stopped;
    }
    if paused {
        PlaybackState::Paused
    } else {
        PlaybackState::Playing
    }
}
