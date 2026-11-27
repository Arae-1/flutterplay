// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/records.h"

#include "ui/shim/recordsdata.h"
#include "ui/shim/streaminfo.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QLocale>
#include <QMetaProperty>

namespace Flutterplay::Shim
{
namespace
{
/// A gadget of type T with the properties that the map has. A property that the map does not have keeps its default value.
template<typename T>
T gadgetValueFrom(const QMap<QString, QVariant> &fields)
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
    return record;
}

template<typename T>
QVariant gadgetFrom(const QMap<QString, QVariant> &fields)
{
    return QVariant::fromValue(gadgetValueFrom<T>(fields));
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

QString dayKey(std::int64_t playedAtMs)
{
    return QDateTime::fromMSecsSinceEpoch(playedAtMs).date().toString(Qt::ISODate);
}

QString dayLabel(const QString &dayKey)
{
    const QDate date = QDate::fromString(dayKey, Qt::ISODate);
    const QDate today = QDate::currentDate();
    if (!date.isValid()) {
        return dayKey;
    }
    if (date == today) {
        return i18nc("@title:group day of the history", "Today");
    }
    if (date == today.addDays(-1)) {
        return i18nc("@title:group day of the history", "Yesterday");
    }
    return QLocale().toString(date, QLocale::LongFormat);
}

QVariant songVariant(const QMap<QString, QVariant> &fields)
{
    Song song = gadgetValueFrom<Song>(fields);
    const auto real = [&fields](const char *name) {
        return fields.value(QLatin1String(name)).toDouble();
    };
    song.replayGainTrackGain = real("replayGainTrackGain");
    song.replayGainAlbumGain = real("replayGainAlbumGain");
    song.replayGainTrackPeak = real("replayGainTrackPeak");
    song.replayGainAlbumPeak = real("replayGainAlbumPeak");
    song.replayGainBaseGain = real("replayGainBaseGain");
    song.replayGainFallbackGain = real("replayGainFallbackGain");
    return QVariant::fromValue(song);
}
} // namespace Flutterplay::Shim
