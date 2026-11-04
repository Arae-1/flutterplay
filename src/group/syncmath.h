// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/syncmessages.h"

namespace Araeplay
{
/// Return the position that a member must have now, in nanoseconds.
/// A negative value means that the track has not started yet.
/// @param state the last state of the host
/// @param hostNowNs the present time on the clock of the host
/// @param latencyOffsetNs the manual offset of the member for its audio device
constexpr qint64 targetPositionNs(const StateMessage &state, qint64 hostNowNs, qint64 latencyOffsetNs)
{
    return state.positionNs + qint64(double(hostNowNs - state.hostTimeNs) * state.speed) + latencyOffsetNs;
}

/// One reading of the audio position of one player.
struct PositionReading {
    qint64 positionNs = 0;
    qint64 readAtNs = 0; ///< time of the reading on a clock that all readings share
    double speed = 1.0;
};

/// Return how far @p other is ahead of @p reference, in nanoseconds.
/// The two readings are not made at the same time. The function moves @p other to the time of @p reference.
constexpr qint64 offsetBetween(const PositionReading &reference, const PositionReading &other)
{
    const qint64 otherAtReference = other.positionNs + qint64(double(reference.readAtNs - other.readAtNs) * other.speed);
    return otherAtReference - reference.positionNs;
}
} // namespace Araeplay
