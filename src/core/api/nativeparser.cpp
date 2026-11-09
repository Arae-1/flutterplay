// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/nativeparser.h"

namespace Araeplay::NativeParser
{
Song parseSong(const QJsonObject &object)
{
    Song song;
    song.id = object.value(QStringLiteral("id")).toString();
    song.title = object.value(QStringLiteral("title")).toString();
    song.albumId = object.value(QStringLiteral("albumId")).toString();
    song.albumName = object.value(QStringLiteral("album")).toString();
    song.artistId = object.value(QStringLiteral("artistId")).toString();
    song.artistName = object.value(QStringLiteral("artist")).toString();
    song.trackNumber = object.value(QStringLiteral("trackNumber")).toInt();
    song.discNumber = object.value(QStringLiteral("discNumber")).toInt();
    song.durationMs = static_cast<qint64>(object.value(QStringLiteral("duration")).toDouble() * 1000.0 + 0.5);
    song.year = object.value(QStringLiteral("year")).toInt();
    song.genre = object.value(QStringLiteral("genre")).toString();
    song.suffix = object.value(QStringLiteral("suffix")).toString();
    song.bitRate = object.value(QStringLiteral("bitRate")).toInt();
    song.size = object.value(QStringLiteral("size")).toInteger();
    song.path = object.value(QStringLiteral("path")).toString();
    song.starredAt = object.value(QStringLiteral("starredAt")).toString();
    song.rating = object.value(QStringLiteral("rating")).toInt();
    song.playCount = object.value(QStringLiteral("playCount")).toInteger();
    song.updatedAt = object.value(QStringLiteral("updatedAt")).toString();

    const auto optionalNumber = [&object](const char *key) {
        const QJsonValue value = object.value(QLatin1String(key));
        return value.isDouble() ? value.toDouble() : qQNaN();
    };
    song.replayGainTrackGain = optionalNumber("rgTrackGain");
    song.replayGainAlbumGain = optionalNumber("rgAlbumGain");
    song.replayGainTrackPeak = optionalNumber("rgTrackPeak");
    song.replayGainAlbumPeak = optionalNumber("rgAlbumPeak");
    return song;
}
} // namespace Araeplay::NativeParser
