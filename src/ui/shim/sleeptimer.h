// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object SleepTimer (the msgids of sleeptimer.cpp, the same contexts). The rules are in
// flutterplay_desktop_logic::sleep_timer. The numbers come from the core.

#include <QString>

namespace Flutterplay::Shim
{
/// The badge of hours and minutes that are left, for example "1h05".
QString sleepBadgeHoursText(int hours, int minutes);
/// The badge of whole minutes that are left, for example "23m".
QString sleepBadgeMinutesText(int minutes);
/// The badge of seconds that are left, for example "45s".
QString sleepBadgeSecondsText(int seconds);
/// The status line of a time timer. The argument is the time that is left, as "m:ss" or "h:mm:ss".
QString sleepTimeLeftStatus(const QString &remaining);
/// The status line of a timer that waits for the end of the song.
QString sleepEndOfSongStatus();
/// The status line of a timer that waits for the end of the album.
QString sleepEndOfAlbumStatus();
/// The status line of a timer that waits for the end of the queue.
QString sleepEndOfQueueStatus();
} // namespace Flutterplay::Shim
