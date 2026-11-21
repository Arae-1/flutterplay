// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/records.h"

#include "core/api/records.h"
#include "core/player/streaminfo.h"

#include <QMetaProperty>

namespace Araeplay::Shim
{
namespace
{
/// A gadget of type T with the properties that the map has. A property that the map does not have keeps its default value.
template<typename T>
QVariant gadgetFrom(const QMap<QString, QVariant> &fields)
{
    T record;
    const QMetaObject *type = &T::staticMetaObject;
    for (int i = type->propertyOffset(); i < type->propertyCount(); ++i) {
        const QMetaProperty property = type->property(i);
        const auto found = fields.constFind(QString::fromLatin1(property.name()));
        if (found != fields.constEnd()) {
            property.writeOnGadget(&record, found.value());
        }
    }
    return QVariant::fromValue(record);
}
} // namespace

QVariant recordAlbum(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<Album>(fields);
}

QVariant recordArtist(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<Artist>(fields);
}

QVariant recordSong(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<Song>(fields);
}

QVariant recordGenre(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<Genre>(fields);
}

QVariant recordPlaylist(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<Playlist>(fields);
}
QVariant recordStreamInfo(const QMap<QString, QVariant> &fields)
{
    return gadgetFrom<StreamInfo>(fields);
}
} // namespace Araeplay::Shim
