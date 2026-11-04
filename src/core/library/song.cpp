// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/song.h"

namespace Araeplay
{
QString formatDuration(qint64 durationMs)
{
    const qint64 totalSeconds = qMax<qint64>(durationMs, 0) / 1000;
    const qint64 hours = totalSeconds / 3600;
    const qint64 minutes = (totalSeconds / 60) % 60;
    const qint64 seconds = totalSeconds % 60;

    if (hours > 0) {
        return QStringLiteral("%1:%2:%3").arg(hours).arg(minutes, 2, 10, QLatin1Char('0')).arg(seconds, 2, 10, QLatin1Char('0'));
    }
    return QStringLiteral("%1:%2").arg(minutes).arg(seconds, 2, 10, QLatin1Char('0'));
}
} // namespace Araeplay
