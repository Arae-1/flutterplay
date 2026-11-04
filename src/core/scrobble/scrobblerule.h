// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtTypes>

namespace Araeplay
{
/// Return true when a song counts as played.
/// The song must be longer than 30 seconds. The listener must have played at least half of
/// the song, or at least 4 minutes of it.
bool isScrobbleDue(qint64 playedMs, qint64 durationMs);
} // namespace Araeplay
