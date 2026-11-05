// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/replaygain.h"

#include <algorithm>
#include <cmath>

namespace Araeplay
{
namespace
{
double clampedNumber(double value, double low, double high)
{
    return std::isnan(value) ? 0.0 : std::clamp(value, low, high);
}

bool isPeak(double value)
{
    return !std::isnan(value) && value > 0.0;
}
} // namespace

ReplayGainSettings ReplayGainSettings::clamped() const
{
    ReplayGainSettings result = *this;
    result.preampDb = clampedNumber(preampDb, kMinPreampDb, kMaxPreampDb);
    result.fallbackDb = clampedNumber(fallbackDb, kMinFallbackDb, kMaxFallbackDb);
    return result;
}

double ReplayGainSettings::gainDb(const Song &song, bool albumInOrder) const
{
    if (mode == Mode::Off) {
        return 0.0;
    }
    const bool wantsAlbum = mode == Mode::Album || (mode == Mode::Auto && albumInOrder);

    double gain = std::nan("");
    double peak = std::nan("");
    if (wantsAlbum && !std::isnan(song.replayGainAlbumGain)) {
        gain = song.replayGainAlbumGain;
        peak = song.replayGainAlbumPeak;
    } else {
        gain = song.replayGainTrackGain;
        peak = song.replayGainTrackPeak;
    }
    if (std::isnan(gain)) {
        return std::clamp(fallbackDb, kMinGainDb, kMaxGainDb);
    }

    gain += preampDb;
    if (preventClipping) {
        // The peak is the highest sample as a factor of full scale. The gain in dB that brings it to full scale is -20 log10(peak).
        const double limit = isPeak(peak) ? -20.0 * std::log10(peak) : 0.0;
        gain = std::min(gain, limit);
    }
    return std::clamp(gain, kMinGainDb, kMaxGainDb);
}
} // namespace Araeplay
