// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// One song as the cache stores it.
struct Song {
    QString id;
    QString title;
    QString artistName;
    QString albumId;
    qint64 durationMs = 0;
};

/// Format a duration as "m:ss", or as "h:mm:ss" for one hour or more.
QString formatDuration(qint64 durationMs);
} // namespace Araeplay
