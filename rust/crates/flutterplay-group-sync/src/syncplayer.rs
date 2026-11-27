// SPDX-License-Identifier: GPL-3.0-or-later
//! The player that the host and the member drive (`syncplayer.h` of the C++ code).

/// The player that `SyncHost` and `SyncGuest` drive. It has the few functions that the sync logic needs.
///
/// The player tells the machine about two events.
/// The owner of the player calls `on_loaded` when the file is ready to play, and seeking is possible.
/// The owner calls `on_restarted` when a seek, or a start after a load, is finished and the audio plays again from the new position.
/// A player never gives an event from inside `load` or `seek`.
/// The event comes later, from the event loop of the owner, as the events of `MpvPlayer` do.
/// A load gives `on_loaded` and then `on_restarted`.
pub trait SyncPlayer {
    /// Replace the current file with the file at `url`. The file starts to play, or it is held paused.
    fn load(&mut self, url: &str, start_paused: bool);

    /// Seek to an exact position in the current file.
    fn seek(&mut self, seconds: f64);

    fn set_paused(&mut self, paused: bool);

    /// Set the playback speed. The pitch stays the same.
    fn set_speed(&mut self, speed: f64);

    /// The audio position in seconds, including the delay of the audio driver. No value when no audio plays.
    fn audio_pts(&self) -> Option<f64>;

    /// True when a seek to this position works now.
    /// A stream of a transcoder cannot seek to a position that the player has not read yet.
    /// The player drops such a seek and sends no event. `SyncGuest` does not seek then. It waits for the data.
    /// The default is true: a player that always seeks.
    fn can_seek_to(&self, _seconds: f64) -> bool {
        true
    }

    /// The position at which a new stream starts, when `seek(seconds)` needs a new stream of the song.
    /// A stream of a transcoder cannot seek to a position that the player has not read.
    /// The server can start the stream there, at a whole second at or after `seconds`.
    /// Then `seek` with this position loads that stream, held paused, and gives `on_restarted` when it is ready.
    /// The position of `audio_pts` is the position in the song. No value when `seek` is a normal seek.
    /// The new stream costs a start of the transcoder. It reads the data again.
    /// The default is no value.
    fn reload_start(&self, _seconds: f64) -> Option<f64> {
        None
    }
}
