// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace Flutterplay
{
/// What a row of the queue of writes does. The numbers are stored.
enum class WriteKind {
    Scrobble = 0, ///< payload: song, time (milliseconds since 1 January 1970)
    Star = 1, ///< payload: item, itemKind (the number of ItemKind)
    Unstar = 2, ///< payload: item, itemKind
    Rating = 3, ///< payload: song, rating (0 to 5)
    PlayQueue = 4, ///< payload: songs (the ids), index, position (milliseconds)
};
} // namespace Flutterplay
