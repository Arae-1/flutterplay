// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/sleeptimer.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
QString sleepBadgeHoursText(int hours, int minutes)
{
    return i18nc("@label very short: hours and minutes that are left, for a small badge", "%1h%2", hours,
                 QStringLiteral("%1").arg(minutes % 60, 2, 10, QLatin1Char('0')));
}

QString sleepBadgeMinutesText(int minutes)
{
    return i18nc("@label very short: minutes that are left, for a small badge", "%1m", minutes);
}

QString sleepBadgeSecondsText(int seconds)
{
    return i18nc("@label very short: seconds that are left, for a small badge", "%1s", seconds);
}

QString sleepTimeLeftStatus(const QString &remaining)
{
    return i18nc("@info:tooltip %1 is the time that is left", "Sleep timer: %1 left", remaining);
}

QString sleepEndOfSongStatus()
{
    return i18nc("@info:tooltip", "Sleep timer: stops at the end of the song");
}

QString sleepEndOfAlbumStatus()
{
    return i18nc("@info:tooltip", "Sleep timer: stops at the end of the album");
}

QString sleepEndOfQueueStatus()
{
    return i18nc("@info:tooltip", "Sleep timer: stops at the end of the queue");
}
} // namespace Flutterplay::Shim
