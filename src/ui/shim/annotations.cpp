// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/annotations.h"

#include "ui/shim/recordsdata.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
int markKindOf(const QVariant &item)
{
    if (item.canConvert<Song>()) {
        return 0;
    }
    if (item.canConvert<Album>()) {
        return 1;
    }
    if (item.canConvert<Artist>()) {
        return 2;
    }
    return -1;
}

QString markIdOf(const QVariant &item)
{
    if (item.canConvert<Song>()) {
        return item.value<Song>().id;
    }
    if (item.canConvert<Album>()) {
        return item.value<Album>().id;
    }
    if (item.canConvert<Artist>()) {
        return item.value<Artist>().id;
    }
    return {};
}

QString markNameOf(const QVariant &item)
{
    if (item.canConvert<Song>()) {
        return item.value<Song>().title;
    }
    if (item.canConvert<Album>()) {
        return item.value<Album>().name;
    }
    if (item.canConvert<Artist>()) {
        return item.value<Artist>().name;
    }
    return {};
}

bool markItemValid(const QVariant &item)
{
    if (item.canConvert<Song>()) {
        const Song song = item.value<Song>();
        return !song.id.isEmpty() && !song.isRadio();
    }
    return !markIdOf(item).isEmpty();
}

QString starFailedText(bool starred, const QString &name, const QString &reason)
{
    return starred ? i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be added to the favorites: %2", name, reason)
                   : i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be removed from the favorites: %2", name, reason);
}

QString ratingFailedText(const QString &name, const QString &reason)
{
    return i18nc("@info %1 is the name of a song; %2 is the reason", "The rating of \"%1\" could not be saved: %2", name, reason);
}
} // namespace Flutterplay::Shim
