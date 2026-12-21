// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/offlinecontrollerparts.h"

#include <KFormat>
#include <KLocalizedString>

namespace Flutterplay::Shim
{
QString formatBytes(std::int64_t bytes)
{
    return KFormat().formatByteSize(static_cast<double>(bytes));
}

QString kindText(std::uint8_t kind)
{
    switch (kind) {
    case 1:
        return i18nc("@item kind of a downloaded item", "Album");
    case 2:
        return i18nc("@item kind of a downloaded item", "Playlist");
    default:
        break;
    }
    return i18nc("@item kind of a downloaded item", "Song");
}

QString songCountText(std::int32_t songs)
{
    return i18ncp("@info", "%1 song", "%1 songs", songs);
}

QString readyOfText(std::int32_t playable, std::int32_t all)
{
    // The plural form follows the first number, which is the number of all songs.
    return i18ncp("@info ready songs of all songs", "%2 of %1 song", "%2 of %1 songs", all, playable);
}

QString failedText(std::int32_t count)
{
    return i18nc("@info", "%1 failed", count);
}

QString missingText(std::int32_t count)
{
    return i18nc("@info", "%1 not on the server any more", count);
}

QString stateTipText(std::uint8_t state, const QString &reason)
{
    switch (state) {
    case 1:
        return i18nc("@info:tooltip", "Waits for the download");
    case 2:
        return i18nc("@info:tooltip", "Downloading");
    case 3:
        return i18nc("@info:tooltip", "Available offline");
    case 4:
        return reason.isEmpty() ? i18nc("@info:tooltip", "The download failed") : i18nc("@info:tooltip", "The download failed: %1", reason);
    default:
        break;
    }
    return {};
}

QString pinFailedText(const QString &name, const QString &reason)
{
    return i18nc("@info:status", "“%1” cannot be made available offline: %2", name, reason);
}

QString offlineGuardText()
{
    return i18nc("@info:status", "This is not possible in offline mode.");
}

QString redownloadQueuedText(std::int32_t count)
{
    return i18ncp("@info:status", "%1 song is queued for a new download.", "%1 songs are queued for a new download.", count);
}

QString redownloadNothingText()
{
    return i18nc("@info:status", "All songs have this quality already.");
}

QString redownloadFailedText()
{
    return i18nc("@info:status", "The library cache failed.");
}

QString exportSavedText(std::int32_t saved, std::int32_t failed)
{
    if (failed == 0) {
        if (saved == 1) {
            return i18nc("@info:status", "Saved to Downloads");
        }
        return i18ncp("@info:status", "Saved %1 song to Downloads", "Saved %1 songs to Downloads", saved);
    }
    return i18ncp("@info:status", "Saved %1 song to Downloads (%2 failed)", "Saved %1 songs to Downloads (%2 failed)", saved, failed);
}

QString exportFailedText(const QString &reason)
{
    return reason.isEmpty() ? i18nc("@info:status", "Download failed") : i18nc("@info:status", "Download failed: %1", reason);
}
} // namespace Flutterplay::Shim
