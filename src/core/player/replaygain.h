// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

namespace Araeplay
{
/// The options of ReplayGain, and the gain that they give to a song.
///
/// The gain comes from the values that the server sends with the song (the OpenSubsonic object "replayGain", the native
/// fields "rg..."), not from the tags in the stream. A stream that the server transcodes has no tags, and the tags in a
/// raw stream can differ from the values of the server. So the player never uses the options "replaygain" of mpv. The
/// player gets the result of gainDb() as the mpv option "volume-gain" of the file.
struct ReplayGainSettings {
    enum class Mode {
        Off, ///< No gain.
        Track, ///< The track gain.
        Album, ///< The album gain. A song without an album gain gets its track gain.
        Auto, ///< The album gain when the queue plays the album of the song in its order, else the track gain.
    };

    /// The range of the preamp and of the fallback gain in dB.
    static constexpr double kMinPreampDb = -15.0;
    static constexpr double kMaxPreampDb = 15.0;
    static constexpr double kMinFallbackDb = -15.0;
    static constexpr double kMaxFallbackDb = 15.0;
    /// The range of the option "volume-gain" of mpv, which is the default range of the options "volume-gain-min" and "volume-gain-max".
    static constexpr double kMinGainDb = -96.0;
    static constexpr double kMaxGainDb = 12.0;

    Mode mode = Mode::Auto;
    /// Added to the gain of a song that has data. A song that gets the fallback gain does not get the preamp.
    double preampDb = 0.0;
    /// The gain of a song that has no gain value for the mode.
    double fallbackDb = 0.0;
    /// Lower the gain of a song so that its peak stays at or below full scale. A song without a peak value is treated as if
    /// its peak were at full scale, so it never gets a positive gain.
    bool preventClipping = true;

    friend bool operator==(const ReplayGainSettings &, const ReplayGainSettings &) = default;

    /// The values in their ranges. A value that is out of range, or not a number, is moved to the range.
    ReplayGainSettings clamped() const;

    /// The gain in dB for a song. "albumInOrder" is true when the queue plays the album of the song in its order. Only the
    /// mode Auto looks at it. The result is 0 when the mode is Off.
    double gainDb(const Song &song, bool albumInOrder) const;
};
} // namespace Araeplay
