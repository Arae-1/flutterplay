// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/playlists.h"

#include "ui/shim/recordsdata.h"

#include <KLocalizedString>

#include <QClipboard>
#include <QGuiApplication>

namespace Flutterplay::Shim
{
QString playlistSongId(const QVariant &value)
{
    if (value.canConvert<Song>()) {
        return value.value<Song>().id;
    }
    return value.toMap().value(QStringLiteral("id")).toString();
}

QString queueCodeErrorText(int code)
{
    switch (code) {
    case 0:
        return i18nc("@info", "This is not an Flutterplay queue code.");
    case 1:
        return i18nc("@info", "This queue code is from a newer version of the application. Update the application to read it.");
    case 2:
        return i18nc("@info", "This queue code is damaged. Copy it again from its source.");
    case 3:
        return i18nc("@info", "This queue code is too large.");
    case 4:
        return i18nc("@info", "This queue code contains no songs.");
    case 5:
        return i18nc("@info", "This queue code contains a song that is not valid.");
    case 6:
        return i18nc("@info", "The file cannot be read.");
    default:
        return {};
    }
}

QString playlistCreatedText(const QString &name)
{
    return i18nc("@info", "Created playlist “%1”.", name);
}

QString playlistRenamedText(const QString &name)
{
    return i18nc("@info", "Renamed playlist to “%1”.", name);
}

QString smartPlaylistUpdatedText(const QString &name)
{
    return i18nc("@info", "Updated smart playlist “%1”.", name);
}

QString playlistSharedText()
{
    return i18nc("@info", "Playlist is now shared.");
}

QString playlistPrivateText()
{
    return i18nc("@info", "Playlist is now private.");
}

QString playlistDeletedText(const QString &name)
{
    return i18nc("@info", "Deleted playlist “%1”.", name);
}

QString songsAddedText(int count, const QString &name)
{
    return i18ncp("@info", "Added 1 song to “%2”.", "Added %1 songs to “%2”.", count, name);
}

QString songRemovedText(const QString &name)
{
    return i18nc("@info", "Removed song from “%1”.", name);
}

QString playlistCodeCopiedText()
{
    return i18nc("@info", "Playlist code copied");
}

QString playlistSavedText()
{
    return i18nc("@info", "Playlist saved");
}

QString fileCannotBeWrittenText()
{
    return i18nc("@info", "The file cannot be written.");
}

void copyToClipboard(const QString &text)
{
    if (QClipboard *clipboard = QGuiApplication::clipboard()) {
        clipboard->setText(text);
    }
}

QString localPathOf(const QUrl &url)
{
    return url.isLocalFile() ? url.toLocalFile() : QString();
}
} // namespace Flutterplay::Shim
