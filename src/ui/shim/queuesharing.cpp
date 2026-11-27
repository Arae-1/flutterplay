// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/queuesharing.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
QString queueSharingSummaryText(int songs, const QString &duration)
{
    return i18nc("@info number of songs and their total length", "%1 · %2", i18np("%1 song", "%1 songs", songs), duration);
}

QString queueSharingMissingText(int count)
{
    return count > 0 ? i18np("%1 song is not available on this server.", "%1 songs are not available on this server.", count) : QString();
}

QString queueSharingAddedText(int added, int notAvailable)
{
    QString message = i18np("Added %1 song.", "Added %1 songs.", added);
    if (notAvailable > 0) {
        message += QLatin1Char(' ') + i18np("%1 was not available on this server.", "%1 were not available on this server.", notAvailable);
    }
    return message;
}

QString queueSharingTooManyText()
{
    return i18nc("@info", "The queue has too many songs to share.");
}

QString queueSharingCannotShareText()
{
    return i18nc("@info", "The queue cannot be shared.");
}

QString queueSharingFileWriteText()
{
    return i18nc("@info", "The file cannot be written.");
}

QString queueSharingNoServerText()
{
    return i18nc("@info", "The songs cannot be looked up. Sign in to a server first.");
}

QString queueSharingServerFailedText()
{
    return i18nc("@info", "The server did not answer. Try again later.");
}
} // namespace Flutterplay::Shim
