// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/liststats.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QMetaProperty>
#include <QTime>

namespace Flutterplay::Shim
{
namespace
{
/// Make a gadget of the type T. Each writable property takes the field of the same name.
template<typename T>
QVariant makeGadget(const QVariantMap &fields)
{
    T value;
    const QMetaObject &meta = T::staticMetaObject;
    for (int i = 0; i < meta.propertyCount(); ++i) {
        const QMetaProperty property = meta.property(i);
        const QString name = QString::fromLatin1(property.name());
        if (property.isWritable() && fields.contains(name)) {
            property.writeOnGadget(&value, fields.value(name));
        }
    }
    return QVariant::fromValue(value);
}
} // namespace

std::int64_t periodSince(std::int64_t nowMs, int days)
{
    const QDate today = QDateTime::fromMSecsSinceEpoch(nowMs).date();
    return QDateTime(today.addDays(-(days - 1)), QTime(0, 0, 0)).toMSecsSinceEpoch();
}

QString formatListeningTime(std::int64_t durationMs)
{
    const qint64 totalSeconds = qMax<qint64>(durationMs, 0) / 1000;
    if (totalSeconds == 0) {
        return i18nc("@info listening duration", "0 min");
    }
    if (totalSeconds < 60) {
        return i18nc("@info listening duration in seconds", "%1 s", totalSeconds);
    }
    const qint64 totalMinutes = totalSeconds / 60;
    const qint64 hours = totalMinutes / 60;
    const qint64 minutes = totalMinutes % 60;
    if (hours == 0) {
        return i18nc("@info listening duration in minutes", "%1 min", totalMinutes);
    }
    if (minutes == 0) {
        return i18nc("@info listening duration in hours", "%1 h", hours);
    }
    return i18nc("@info listening duration in hours and minutes", "%1 h %2 min", hours, minutes);
}

QVariant topArtistStat(const QVariantMap &fields)
{
    return makeGadget<TopArtistStat>(fields);
}

QVariant topAlbumStat(const QVariantMap &fields)
{
    return makeGadget<TopAlbumStat>(fields);
}

QVariant topSongStat(const QVariantMap &fields)
{
    // The song is a plain member of the gadget (its property is read-only), so the maker sets it from the field "song".
    TopSongStat value = makeGadget<TopSongStat>(fields).value<TopSongStat>();
    if (fields.contains(QStringLiteral("song"))) {
        value.song = fields.value(QStringLiteral("song")).value<Song>();
    }
    return QVariant::fromValue(value);
}

QVariant dailyPlayCount(const QVariantMap &fields)
{
    return makeGadget<DailyPlayCount>(fields);
}
} // namespace Flutterplay::Shim
