// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/scrobble/scrobblerule.h"

namespace Araeplay
{
bool isScrobbleDue(qint64 playedMs, qint64 durationMs)
{
    constexpr qint64 minimumDurationMs = 30'000;
    constexpr qint64 maximumThresholdMs = 4 * 60 * 1000;

    if (durationMs <= minimumDurationMs) {
        return false;
    }
    return playedMs >= durationMs / 2 || playedMs >= maximumThresholdMs;
}
} // namespace Araeplay
