// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace Araeplay
{
enum class PlaybackState {
    Stopped,
    Loading,
    Playing,
    Paused,
};

/// Return the state that the user sees.
/// @param fileLoaded true when mpv has a file that is ready to play
/// @param loading true between the start of a file load and the end of the load
/// @param paused the value of the mpv property "pause"
constexpr PlaybackState derivePlaybackState(bool fileLoaded, bool loading, bool paused)
{
    if (loading) {
        return PlaybackState::Loading;
    }
    if (!fileLoaded) {
        return PlaybackState::Stopped;
    }
    return paused ? PlaybackState::Paused : PlaybackState::Playing;
}

/// Return the version of the libmpv client API that the program uses at run time.
/// The high 16 bits are the major version. The low 16 bits are the minor version.
unsigned long mpvClientApiVersion();
} // namespace Araeplay
