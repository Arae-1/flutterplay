// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/libraryquery.h"

#include <QVariantMap>

namespace Araeplay
{
LibraryQuery songQueryFromList(const QVariantMap &list, bool playableOnly)
{
    LibraryQuery query;
    query.entity = LibraryEntity::Song;
    query.playableOnly = playableOnly;
    query.albumId = list.value(QStringLiteral("albumId")).toString();
    query.artistId = list.value(QStringLiteral("artistId")).toString();
    query.genre = list.value(QStringLiteral("genre")).toString();
    query.playlistId = list.value(QStringLiteral("playlistId")).toString();
    query.starredOnly = list.value(QStringLiteral("starredOnly")).toBool();
    query.sort = list.value(QStringLiteral("sort")).toString();
    return query;
}
} // namespace Araeplay
