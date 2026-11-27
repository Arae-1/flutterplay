// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/fakenavidrome.h"

#include "testing/subsonicauth.h"
#include "testing/silentmp3.h"

#include <QDateTime>
#include <QJsonDocument>
#include <QLocale>
#include <QTimer>
#include <QtEndian>

#include <algorithm>
#include <functional>

namespace Flutterplay::Testing
{
namespace
{
MockResponse jsonResponse(const QByteArray &body, int status = 200)
{
    MockResponse response;
    response.status = status;
    response.body = body;
    return response;
}

/// The server leaves out a list when it is empty.
QJsonObject withList(QJsonObject object, const QString &key, const QJsonArray &list)
{
    if (!list.isEmpty()) {
        object.insert(key, list);
    }
    return object;
}

/// A WAV file of 16 bit PCM (the header has 44 bytes) without its first "seconds". A body of another kind stays as it is.
QByteArray wavWithoutStart(const QByteArray &wav, int seconds)
{
    constexpr int headerSize = 44;
    if (seconds <= 0 || wav.size() < headerSize || !wav.startsWith("RIFF")) {
        return wav;
    }
    const quint32 byteRate = qFromLittleEndian<quint32>(wav.constData() + 28);
    const qint64 dataSize = wav.size() - headerSize;
    const qint64 cut = std::min<qint64>(dataSize, qint64(seconds) * byteRate);
    QByteArray result = wav.left(headerSize) + wav.mid(headerSize + cut);
    qToLittleEndian<quint32>(quint32(36 + dataSize - cut), result.data() + 4);
    qToLittleEndian<quint32>(quint32(dataSize - cut), result.data() + 40);
    return result;
}

QString songId(int artist, int album, int song)
{
    return QStringLiteral("s%1-%2-%3").arg(artist).arg(album).arg(song);
}

/// The HTTP date of a time stamp, as "Last-Modified" has it.
QByteArray httpDate(const QString &timeStamp)
{
    const QDateTime time = QDateTime::fromString(timeStamp, Qt::ISODate).toUTC();
    return QLocale::c().toString(time, QStringLiteral("ddd, dd MMM yyyy HH:mm:ss 'GMT'")).toLatin1();
}

QByteArray contentTypeOf(const QString &suffix)
{
    if (suffix == QLatin1String("flac")) {
        return "audio/flac";
    }
    if (suffix == QLatin1String("opus") || suffix == QLatin1String("ogg")) {
        return "audio/ogg";
    }
    if (suffix == QLatin1String("aac") || suffix == QLatin1String("m4a")) {
        return "audio/aac";
    }
    return "audio/mpeg";
}
} // namespace

FakeNavidrome::FakeNavidrome(int artists, int albumsPerArtist, int songsPerAlbum, bool useTls, QObject *parent)
    : QObject(parent)
    , m_artists(artists)
    , m_albumsPerArtist(albumsPerArtist)
    , m_songsPerAlbum(songsPerAlbum)
    , m_http(useTls)
    , m_playlists{
          {QStringLiteral("p1"), QStringLiteral("Favourites mix"), user, false, {QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}},
          {QStringLiteral("p2"), QStringLiteral("Empty"), user, true, {}},
      }
{
    m_http.setHandler([this](const MockRequest &request) {
        return handle(request);
    });
}

void FakeNavidrome::addPlaylist(const QString &id, const QString &name, const QString &owner, bool isPublic, const QStringList &songIds)
{
    if (StoredPlaylist *existing = findPlaylist(id)) {
        existing->name = name;
        existing->owner = owner;
        existing->isPublic = isPublic;
        existing->songIds = songIds;
        return;
    }
    m_playlists.append({id, name, owner, isPublic, songIds});
}

void FakeNavidrome::removePlaylist(const QString &id)
{
    for (qsizetype i = 0; i < m_playlists.size(); ++i) {
        if (m_playlists.at(i).id == id) {
            m_playlists.removeAt(i);
            return;
        }
    }
}

void FakeNavidrome::setAlbumSongCount(int artist, int album, int count)
{
    m_albumSongCounts.insert(QStringLiteral("%1-%2").arg(artist).arg(album), count);
}

int FakeNavidrome::songsInAlbum(int artist, int album) const
{
    return m_albumSongCounts.value(QStringLiteral("%1-%2").arg(artist).arg(album), m_songsPerAlbum);
}

QList<QString> FakeNavidrome::allSongIds() const
{
    QList<QString> ids;
    for (int artist = 0; artist < m_artists; ++artist) {
        for (int album = 0; album < m_albumsPerArtist; ++album) {
            for (int song = 0; song < songsInAlbum(artist, album); ++song) {
                if (!removedSongs.contains(songId(artist, album, song))) {
                    ids.append(songId(artist, album, song));
                }
            }
        }
    }
    return ids;
}

QByteArray FakeNavidrome::defaultSongFile(const QString &id)
{
    return silentMp3(1) + id.toUtf8();
}

QByteArray FakeNavidrome::fileOf(const QString &id) const
{
    const auto found = songFiles.constFind(id);
    if (found != songFiles.cend()) {
        return *found;
    }
    QByteArray file = defaultSongFile(id);
    if (defaultSongFileBytes > file.size()) {
        file.append(QByteArray(defaultSongFileBytes - file.size(), '\0'));
    }
    return file;
}

QByteArray FakeNavidrome::transcodeOf(const QByteArray &original, int bitRateKbps)
{
    constexpr int kFullRate = 320;
    constexpr qsizetype kMinimum = 2048;
    const qsizetype wanted = original.size() * std::min(bitRateKbps, kFullRate) / kFullRate;
    return original.left(std::max<qsizetype>(kMinimum, wanted));
}

FakeNavidrome::StoredPlaylist *FakeNavidrome::findPlaylist(const QString &id)
{
    for (StoredPlaylist &playlist : m_playlists) {
        if (playlist.id == id) {
            return &playlist;
        }
    }
    return nullptr;
}

QJsonObject FakeNavidrome::playlistJson(const StoredPlaylist &playlist, bool withEntries) const
{
    QJsonArray entries;
    int duration = 0;
    for (const QString &songId : playlist.songIds) {
        const QJsonObject song = songJsonById(songId);
        if (!song.isEmpty()) {
            duration += song.value(QStringLiteral("duration")).toInt();
            entries.append(song);
        }
    }
    QJsonObject object{{"id", playlist.id},
                       {"name", playlist.name},
                       {"owner", playlist.owner},
                       {"public", playlist.isPublic},
                       {"songCount", static_cast<int>(entries.size())},
                       {"duration", duration},
                       {"created", QStringLiteral("2026-09-01T00:00:00.5Z")},
                       {"changed", QStringLiteral("2026-10-01T00:00:00.5Z")},
                       {"coverArt", QStringLiteral("pl-%1").arg(playlist.id)}};
    if (withEntries && !entries.isEmpty()) {
        object.insert(QStringLiteral("entry"), entries);
    }
    return object;
}

bool FakeNavidrome::start()
{
    return m_http.start();
}

QJsonObject FakeNavidrome::artistJson(int artist) const
{
    const QString name = QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'));
    QJsonObject object{{"id", QStringLiteral("ar%1").arg(artist)},
                       {"name", name},
                       {"sortName", name.toLower()},
                       {"albumCount", m_albumsPerArtist},
                       {"lastModified", QString(QStringLiteral("2026-10-01T00:00:00Z"))}};
    // An artist with no image has no cover art id and no image address.
    if (!artistsWithoutImage.contains(artist)) {
        object.insert(QStringLiteral("coverArt"), QStringLiteral("ar-ar%1").arg(artist));
        object.insert(QStringLiteral("artistImageUrl"), QStringLiteral("%1/rest/getCoverArt?id=ar-ar%2").arg(m_http.url().toString()).arg(artist));
    }
    return object;
}

QString FakeNavidrome::genreOf(int album) const
{
    if (!messyGenres) {
        return album % 2 == 0 ? QStringLiteral("Rock") : QStringLiteral("Pop");
    }
    // The text of the genre of an album or a song can differ in case from the genre list. Some albums have no genre.
    switch (album % 4) {
    case 0:
        return QStringLiteral("Rock");
    case 1:
        return QStringLiteral("pop");
    case 2:
        return QStringLiteral("rock");
    default:
        return {};
    }
}

QJsonObject FakeNavidrome::albumJson(int artist, int album) const
{
    QJsonObject object{{"id", QStringLiteral("al%1-%2").arg(artist).arg(album)},
                       {"name", QStringLiteral("Album %1-%2").arg(artist, 4, 10, QLatin1Char('0')).arg(album)},
                       {"artist", QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'))},
                       {"artistId", QStringLiteral("ar%1").arg(artist)},
                       {"year", 1990 + album},
                       {"songCount", m_songsPerAlbum},
                       {"duration", m_songsPerAlbum * songSeconds},
                       {"coverArt", QStringLiteral("al-al%1-%2").arg(artist).arg(album)},
                       {"created", QStringLiteral("2026-%1-01T00:00:00Z").arg(1 + (artist + album) % 9, 2, 10, QLatin1Char('0'))}};
    // The server leaves out the genre of an album that has none.
    if (!genreOf(album).isEmpty()) {
        object.insert(QStringLiteral("genre"), genreOf(album));
    }
    return object;
}

std::optional<FakeNavidrome::ReplayGain> FakeNavidrome::replayGainOf(int album, int song)
{
    if (song % 4 == 3) {
        return std::nullopt;
    }
    return ReplayGain{-4.5 - song, -6.0 - album, 0.8 + 0.05 * song, 0.95};
}

QString FakeNavidrome::songTitle(int artist, int album, int song) const
{
    const QString title = QStringLiteral("Song %1-%2-%3").arg(artist, 4, 10, QLatin1Char('0')).arg(album).arg(song, 2, 10, QLatin1Char('0'));
    if (!spreadTitles) {
        return title;
    }
    const qint64 index = (static_cast<qint64>(artist) * m_albumsPerArtist + album) * m_songsPerAlbum + song;
    const int block = static_cast<int>(qMin<qint64>(25, index * 26 / qMax(1, totalSongs())));
    return QStringLiteral("%1 - %2").arg(QChar(u'A' + block), title);
}

QJsonObject FakeNavidrome::songJson(int artist, int album, int song) const
{
    QJsonObject gain{{"fallbackGain", kFallbackGain}};
    if (const auto values = replayGainOf(album, song)) {
        gain.insert(QStringLiteral("trackGain"), values->trackGain);
        gain.insert(QStringLiteral("albumGain"), values->albumGain);
        gain.insert(QStringLiteral("trackPeak"), values->trackPeak);
        gain.insert(QStringLiteral("albumPeak"), values->albumPeak);
        gain.insert(QStringLiteral("baseGain"), 0.0);
    }
    return withUserState(QJsonObject{{"replayGain", gain},
                       {"id", songId(artist, album, song)},
                       {"title", songTitle(artist, album, song)},
                       {"albumId", QStringLiteral("al%1-%2").arg(artist).arg(album)},
                       {"album", QStringLiteral("Album %1-%2").arg(artist, 4, 10, QLatin1Char('0')).arg(album)},
                       {"artistId", QStringLiteral("ar%1").arg(artist)},
                       {"artist", QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'))},
                       {"track", song + 1},
                       {"discNumber", 1},
                       {"duration", songSeconds},
                       {"year", 1990 + album},
                       {"genre", genreOf(album)},
                       {"suffix", songSuffixes.value(songId(artist, album, song), QStringLiteral("flac"))},
                       {"bitRate", 900},
                       {"size", songSizes.value(songId(artist, album, song), 30'000'000)},
                       {"path", QStringLiteral("a/b/c.flac")},
                       {"coverArt", songsShareAlbumCover ? QStringLiteral("al-al%1-%2").arg(artist).arg(album) : QString(QStringLiteral("mf-") + songId(artist, album, song))}});
}

QJsonObject FakeNavidrome::withUserState(QJsonObject song) const
{
    const QString id = song.value(QStringLiteral("id")).toString();
    if (starredIds.contains(id)) {
        song.insert(QStringLiteral("starred"), QStringLiteral("2026-10-01T00:00:00Z"));
    }
    // The server leaves out a rating of 0, and a play count of 0 is left out as well.
    if (ratings.value(id) > 0) {
        song.insert(QStringLiteral("userRating"), ratings.value(id));
    }
    if (playCounts.value(id) > 0) {
        song.insert(QStringLiteral("playCount"), playCounts.value(id));
    }
    return song;
}

bool FakeNavidrome::knows(const QString &id) const
{
    const QStringList parts = id.mid(id.startsWith(QLatin1String("al")) ? 2 : id.startsWith(QLatin1String("ar")) ? 2 : 1).split(QLatin1Char('-'));
    const auto inRange = [&parts](int index, int limit) {
        bool ok = false;
        const int value = parts.value(index).toInt(&ok);
        return ok && value >= 0 && value < limit;
    };
    if (id.startsWith(QLatin1String("ar"))) {
        return parts.size() == 1 && inRange(0, m_artists);
    }
    if (id.startsWith(QLatin1String("al"))) {
        return parts.size() == 2 && inRange(0, m_artists) && inRange(1, m_albumsPerArtist);
    }
    return id.startsWith(QLatin1Char('s')) && parts.size() == 3 && inRange(0, m_artists) && inRange(1, m_albumsPerArtist)
        && inRange(2, songsInAlbum(parts.at(0).toInt(), parts.at(1).toInt())) && !removedSongs.contains(id);
}

MockResponse FakeNavidrome::handleAnnotation(const QString &endpoint, const QUrlQuery &parameters)
{
    if (endpoint == QLatin1String("scrobble")) {
        const QStringList ids = parameters.allQueryItemValues(QStringLiteral("id"));
        if (ids.isEmpty()) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing: id")));
        }
        for (const QString &id : ids) {
            if (!knows(id) || !id.startsWith(QLatin1Char('s'))) {
                return jsonResponse(subsonicFailed(70, QStringLiteral("Data not found")));
            }
        }
        // Like the documentation: "submission" is true when it is left out.
        const bool submission = parameters.queryItemValue(QStringLiteral("submission")) != QLatin1String("false");
        const QStringList times = parameters.allQueryItemValues(QStringLiteral("time"));
        for (int i = 0; i < ids.size(); ++i) {
            scrobbles.append({ids.at(i), times.value(i).toLongLong(), submission});
            if (submission) {
                ++playCounts[ids.at(i)];
            }
        }
        return jsonResponse(subsonicOk({}));
    }
    if (endpoint == QLatin1String("setRating")) {
        const QString id = parameters.queryItemValue(QStringLiteral("id"));
        bool ok = false;
        const int rating = parameters.queryItemValue(QStringLiteral("rating")).toInt(&ok);
        if (id.isEmpty() || !ok) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
        }
        if (!knows(id) || !id.startsWith(QLatin1Char('s'))) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Data not found")));
        }
        if (rating < 0 || rating > 5) {
            return jsonResponse(subsonicFailed(0, QStringLiteral("Invalid rating")));
        }
        ratings.insert(id, rating);
        return jsonResponse(subsonicOk({}));
    }
    // star and unstar: the arguments "id", "albumId", and "artistId" can repeat.
    QStringList ids = parameters.allQueryItemValues(QStringLiteral("id"));
    ids += parameters.allQueryItemValues(QStringLiteral("albumId"));
    ids += parameters.allQueryItemValues(QStringLiteral("artistId"));
    if (ids.isEmpty()) {
        return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
    }
    for (const QString &id : std::as_const(ids)) {
        if (!knows(id)) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Data not found")));
        }
    }
    for (const QString &id : std::as_const(ids)) {
        if (endpoint == QLatin1String("star")) {
            starredIds.insert(id);
        } else {
            starredIds.remove(id);
        }
    }
    return jsonResponse(subsonicOk({}));
}

QJsonObject FakeNavidrome::songJsonById(const QString &id) const
{
    const QStringList parts = id.mid(1).split(QLatin1Char('-'));
    if (!id.startsWith(QLatin1Char('s')) || parts.size() != 3 || removedSongs.contains(id)) {
        return {};
    }
    return songJson(parts.at(0).toInt(), parts.at(1).toInt(), parts.at(2).toInt());
}

MockResponse FakeNavidrome::handleSearch(const QUrlQuery &parameters)
{
    // Like Navidrome: the match ignores case, the counts default to 20, and an empty query matches everything.
    const QString needle = parameters.queryItemValue(QStringLiteral("query"), QUrl::FullyDecoded);
    const auto matches = [&needle](const QJsonObject &object, const QString &key) {
        return object.value(key).toString().contains(needle, Qt::CaseInsensitive);
    };
    const auto number = [&parameters](const QString &name, int fallback) {
        const QString text = parameters.queryItemValue(name);
        return text.isEmpty() ? fallback : text.toInt();
    };
    // Collect the matches from the offset on, at most "count" of them.
    const auto collect = [&](const QString &kind, int total, const std::function<QJsonObject(int)> &item, const QString &key) {
        const int count = number(kind + QStringLiteral("Count"), 20);
        int skip = number(kind + QStringLiteral("Offset"), 0);
        QJsonArray found;
        for (int i = 0; i < total && found.size() < count; ++i) {
            const QJsonObject object = item(i);
            if (!matches(object, key)) {
                continue;
            }
            if (skip > 0) {
                --skip;
                continue;
            }
            found.append(object);
        }
        return found;
    };

    QJsonObject result;
    const auto add = [&result](const QString &key, const QJsonArray &found) {
        // The server leaves out a list without matches.
        if (!found.isEmpty()) {
            result.insert(key, found);
        }
    };
    add(QStringLiteral("artist"), collect(QStringLiteral("artist"), m_artists, [this](int i) {
            return artistJson(i);
        }, QStringLiteral("name")));
    add(QStringLiteral("album"), collect(QStringLiteral("album"), totalAlbums(), [this](int i) {
            return albumJson(i / m_albumsPerArtist, i % m_albumsPerArtist);
        }, QStringLiteral("name")));
    add(QStringLiteral("song"), collect(QStringLiteral("song"), totalSongs(), [this](int i) {
            const int album = i / m_songsPerAlbum;
            return songJson(album / m_albumsPerArtist, album % m_albumsPerArtist, i % m_songsPerAlbum);
        }, QStringLiteral("title")));
    return jsonResponse(subsonicOk({{"searchResult3", result}}));
}

MockResponse FakeNavidrome::handlePlayQueue(const QString &endpoint, const QUrlQuery &parameters)
{
    const bool byIndex = endpoint.endsWith(QLatin1String("ByIndex"));
    if (byIndex && !indexBasedQueue) {
        return jsonResponse(subsonicFailed(70, QStringLiteral("The endpoint is not known")));
    }
    if (endpoint.startsWith(QLatin1String("save"))) {
        const QStringList ids = parameters.allQueryItemValues(QStringLiteral("id"));
        int current = 0;
        if (!ids.isEmpty()) {
            if (byIndex) {
                bool ok = false;
                current = parameters.queryItemValue(QStringLiteral("currentIndex")).toInt(&ok);
                if (!ok || current < 0 || current >= ids.size()) {
                    return jsonResponse(subsonicFailed(10, QStringLiteral("Missing parameter currentIndex")));
                }
            } else {
                // Like Navidrome: the first entry with the id is the current entry, and the default is the first entry.
                current = std::max<int>(0, static_cast<int>(ids.indexOf(parameters.queryItemValue(QStringLiteral("current")))));
            }
        }
        playQueue.ids = ids;
        playQueue.current = current;
        playQueue.position = parameters.queryItemValue(QStringLiteral("position")).toLongLong();
        playQueue.changedBy = parameters.queryItemValue(QStringLiteral("c"));
        playQueue.changed = QStringLiteral("2026-11-05T01:02:03.456789012Z");
        ++playQueueSaves;
        return jsonResponse(subsonicOk({}));
    }

    QJsonObject queue;
    queue.insert(QStringLiteral("username"), user);
    if (!playQueue.ids.isEmpty()) {
        QJsonArray entries;
        for (const QString &id : std::as_const(playQueue.ids)) {
            if (const QJsonObject song = songJsonById(id); !song.isEmpty()) {
                entries.append(song);
            }
        }
        queue.insert(QStringLiteral("entry"), entries);
        queue.insert(QStringLiteral("position"), playQueue.position);
        queue.insert(QStringLiteral("changed"), playQueue.changed);
        queue.insert(QStringLiteral("changedBy"), playQueue.changedBy);
        if (byIndex) {
            queue.insert(QStringLiteral("currentIndex"), playQueue.current);
        } else {
            queue.insert(QStringLiteral("current"), playQueue.ids.value(playQueue.current));
        }
    }
    return jsonResponse(subsonicOk({{byIndex ? "playQueueByIndex" : "playQueue", queue}}));
}

MockResponse FakeNavidrome::handleBookmarks(const QString &endpoint, const QUrlQuery &parameters)
{
    if (endpoint == QLatin1String("getBookmarks")) {
        QJsonArray list;
        for (const StoredBookmark &bookmark : std::as_const(bookmarks)) {
            const QJsonObject song = songJsonById(bookmark.songId);
            if (song.isEmpty()) {
                continue;
            }
            QJsonObject entry{
                {"position", bookmark.positionMs},
                {"username", bookmark.username.isEmpty() ? user : bookmark.username},
                {"created", bookmark.created},
                {"changed", bookmark.changed},
                {"entry", song},
            };
            if (!bookmark.comment.isEmpty()) {
                entry.insert(QStringLiteral("comment"), bookmark.comment);
            }
            list.append(entry);
        }
        return jsonResponse(subsonicOk({{"bookmarks", withList({}, QStringLiteral("bookmark"), list)}}));
    }
    if (endpoint == QLatin1String("createBookmark")) {
        const QString id = parameters.queryItemValue(QStringLiteral("id"));
        if (id.isEmpty() || !parameters.hasQueryItem(QStringLiteral("position"))) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
        }
        bool ok = false;
        const qint64 position = parameters.queryItemValue(QStringLiteral("position")).toLongLong(&ok);
        if (!ok || position < 0) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Invalid position")));
        }
        if (!knows(id) || !id.startsWith(QLatin1Char('s'))) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Song not found")));
        }
        const QString comment = parameters.queryItemValue(QStringLiteral("comment"), QUrl::FullyDecoded);
        const QString now = QStringLiteral("2026-11-19T10:00:00Z");
        for (StoredBookmark &existing : bookmarks) {
            if (existing.songId == id) {
                existing.positionMs = position;
                existing.comment = comment;
                existing.changed = now;
                return jsonResponse(subsonicOk({}));
            }
        }
        bookmarks.append({id, position, comment, user, now, now});
        return jsonResponse(subsonicOk({}));
    }
    // deleteBookmark
    const QString id = parameters.queryItemValue(QStringLiteral("id"));
    if (id.isEmpty()) {
        return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
    }
    for (qsizetype i = 0; i < bookmarks.size(); ++i) {
        if (bookmarks.at(i).songId == id) {
            bookmarks.removeAt(i);
            return jsonResponse(subsonicOk({}));
        }
    }
    return jsonResponse(subsonicFailed(70, QStringLiteral("Bookmark not found")));
}

MockResponse FakeNavidrome::handleInternetRadio(const QString &endpoint, const QUrlQuery &parameters)
{
    if (endpoint == QLatin1String("getInternetRadioStations")) {
        QJsonArray list;
        for (const StoredInternetRadioStation &station : std::as_const(radioStations)) {
            QJsonObject entry{
                {"id", station.id},
                {"name", station.name},
                {"streamUrl", station.streamUrl},
            };
            if (!station.homePageUrl.isEmpty()) {
                entry.insert(QStringLiteral("homePageUrl"), station.homePageUrl);
            }
            if (!station.coverArtId.isEmpty()) {
                entry.insert(QStringLiteral("coverArt"), station.coverArtId);
            }
            list.append(entry);
        }
        return jsonResponse(subsonicOk({{"internetRadioStations", withList({}, QStringLiteral("internetRadioStation"), list)}}));
    }
    if (endpoint == QLatin1String("createInternetRadioStation")) {
        const QString name = parameters.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded);
        const QString streamUrl = parameters.queryItemValue(QStringLiteral("streamUrl"), QUrl::FullyDecoded);
        const QString homePageUrl = parameters.queryItemValue(QStringLiteral("homepageUrl"), QUrl::FullyDecoded);
        if (name.isEmpty() || streamUrl.isEmpty()) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
        }
        QString id;
        do {
            id = QStringLiteral("radio-%1").arg(m_nextRadioId++);
        } while (std::any_of(radioStations.cbegin(), radioStations.cend(), [&id](const StoredInternetRadioStation &station) {
            return station.id == id;
        }));
        radioStations.append({id, name, streamUrl, homePageUrl, {}});
        return jsonResponse(subsonicOk({}));
    }
    if (endpoint == QLatin1String("updateInternetRadioStation")) {
        const QString id = parameters.queryItemValue(QStringLiteral("id"), QUrl::FullyDecoded);
        const QString name = parameters.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded);
        const QString streamUrl = parameters.queryItemValue(QStringLiteral("streamUrl"), QUrl::FullyDecoded);
        const QString homePageUrl = parameters.queryItemValue(QStringLiteral("homepageUrl"), QUrl::FullyDecoded);
        if (id.isEmpty() || name.isEmpty() || streamUrl.isEmpty()) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
        }
        for (StoredInternetRadioStation &station : radioStations) {
            if (station.id == id) {
                station.name = name;
                station.streamUrl = streamUrl;
                station.homePageUrl = homePageUrl;
                return jsonResponse(subsonicOk({}));
            }
        }
        return jsonResponse(subsonicFailed(70, QStringLiteral("Internet radio station not found")));
    }
    // deleteInternetRadioStation
    const QString id = parameters.queryItemValue(QStringLiteral("id"), QUrl::FullyDecoded);
    if (id.isEmpty()) {
        return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing")));
    }
    for (qsizetype i = 0; i < radioStations.size(); ++i) {
        if (radioStations.at(i).id == id) {
            radioStations.removeAt(i);
            return jsonResponse(subsonicOk({}));
        }
    }
    return jsonResponse(subsonicFailed(70, QStringLiteral("Internet radio station not found")));
}

QByteArray FakeNavidrome::subsonicOk(const QJsonObject &content) const
{
    QJsonObject response = content;
    response.insert(QStringLiteral("status"), QStringLiteral("ok"));
    response.insert(QStringLiteral("version"), QStringLiteral("1.16.1"));
    response.insert(QStringLiteral("type"), QStringLiteral("navidrome"));
    response.insert(QStringLiteral("serverVersion"), QStringLiteral("0.64.2 (fake)"));
    response.insert(QStringLiteral("openSubsonic"), true);
    return QJsonDocument(QJsonObject{{"subsonic-response", response}}).toJson(QJsonDocument::Compact);
}

QByteArray FakeNavidrome::subsonicFailed(int code, const QString &message) const
{
    const QJsonObject response{{"status", "failed"}, {"version", "1.16.1"}, {"error", QJsonObject{{"code", code}, {"message", message}}}};
    return QJsonDocument(QJsonObject{{"subsonic-response", response}}).toJson(QJsonDocument::Compact);
}

MockResponse FakeNavidrome::errorDocument(const MockRequest &request, int code, const QString &message) const
{
    if (request.query.queryItemValue(QStringLiteral("f")) == QLatin1String("json")) {
        return jsonResponse(subsonicFailed(code, message));
    }
    MockResponse response;
    response.contentType = "application/xml; charset=utf-8";
    response.body = QStringLiteral(R"(<subsonic-response xmlns="http://subsonic.org/restapi" status="failed" version="1.16.1" type="navidrome" openSubsonic="true"><error code="%1" message="%2"></error></subsonic-response>)")
                        .arg(code)
                        .arg(message.toHtmlEscaped())
                        .toUtf8();
    return response;
}

MockResponse FakeNavidrome::handle(const MockRequest &request)
{
    if (controlEnabled && request.path.startsWith(QLatin1String("/__control/"))) {
        return handleControl(request);
    }
    m_hits[request.path]++;
    MockResponse response = request.path.startsWith(QLatin1String("/rest/")) ? handleSubsonic(request) : handleNative(request);
    // The server sends the token again on every answer for a logged in user. The value has no "Bearer " prefix.
    if (!m_nativeToken.isEmpty() && response.status != 401) {
        response.headers.append({"X-Nd-Authorization", m_nativeToken});
    }
    response.delayMs = std::max(response.delayMs, latencyMs);
    return response;
}

QJsonObject FakeNavidrome::controlStateJson() const
{
    const auto stringArray = [](const QStringList &items) {
        QJsonArray array;
        for (const QString &item : items) {
            array.append(item);
        }
        return array;
    };
    const auto sortedSetArray = [&stringArray](const QSet<QString> &items) {
        QStringList list(items.cbegin(), items.cend());
        list.sort();
        return stringArray(list);
    };

    QJsonObject hitsObject;
    for (auto it = m_hits.cbegin(); it != m_hits.cend(); ++it) {
        hitsObject.insert(it.key(), it.value());
    }

    QJsonArray scrobbleArray;
    for (const ScrobbleCall &call : scrobbles) {
        scrobbleArray.append(QJsonObject{
            {QStringLiteral("songId"), call.songId},
            {QStringLiteral("playedAtMs"), call.playedAtMs},
            {QStringLiteral("submission"), call.submission},
        });
    }

    QJsonArray streamCallArray;
    for (const StreamCall &call : streamCalls) {
        streamCallArray.append(QJsonObject{
            {QStringLiteral("songId"), call.songId},
            {QStringLiteral("format"), call.format},
            {QStringLiteral("maxBitRate"), call.maxBitRate},
            {QStringLiteral("range"), call.range},
            {QStringLiteral("status"), call.status},
        });
    }

    QJsonObject ratingsObject;
    for (auto it = ratings.cbegin(); it != ratings.cend(); ++it) {
        ratingsObject.insert(it.key(), it.value());
    }

    QJsonObject playCountsObject;
    for (auto it = playCounts.cbegin(); it != playCounts.cend(); ++it) {
        playCountsObject.insert(it.key(), it.value());
    }

    QJsonArray playlistArray;
    for (const StoredPlaylist &playlist : m_playlists) {
        playlistArray.append(QJsonObject{
            {QStringLiteral("id"), playlist.id},
            {QStringLiteral("name"), playlist.name},
            {QStringLiteral("owner"), playlist.owner},
            {QStringLiteral("isPublic"), playlist.isPublic},
            {QStringLiteral("songIds"), stringArray(playlist.songIds)},
        });
    }

    const QJsonObject queueObject{
        {QStringLiteral("ids"), stringArray(playQueue.ids)},
        {QStringLiteral("current"), playQueue.current},
        {QStringLiteral("position"), playQueue.position},
        {QStringLiteral("changed"), playQueue.changed},
        {QStringLiteral("changedBy"), playQueue.changedBy},
    };

    return QJsonObject{
        {QStringLiteral("hits"), hitsObject},
        {QStringLiteral("scrobbles"), scrobbleArray},
        {QStringLiteral("streamCalls"), streamCallArray},
        {QStringLiteral("annotationCalls"), stringArray(annotationCalls)},
        {QStringLiteral("playQueue"), queueObject},
        {QStringLiteral("playQueueSaves"), playQueueSaves},
        {QStringLiteral("starredIds"), sortedSetArray(starredIds)},
        {QStringLiteral("ratings"), ratingsObject},
        {QStringLiteral("playCounts"), playCountsObject},
        {QStringLiteral("playlists"), playlistArray},
        {QStringLiteral("offline"), offline},
        {QStringLiteral("failingEndpoint"), failingEndpoint},
        {QStringLiteral("nativeEnabled"), nativeEnabled},
        {QStringLiteral("nativeDropsLastSong"), nativeDropsLastSong},
        {QStringLiteral("indexBasedQueue"), indexBasedQueue},
        {QStringLiteral("transcodeOffset"), transcodeOffset},
        {QStringLiteral("emptyStarred"), emptyStarred},
        {QStringLiteral("recentAlbumIds"), stringArray(recentAlbumIds)},
        {QStringLiteral("frequentAlbumIds"), stringArray(frequentAlbumIds)},
        {QStringLiteral("similarSongsAvailable"), similarSongsAvailable},
        {QStringLiteral("artistInfoAvailable"), artistInfoAvailable},
        {QStringLiteral("songLyricsExtension"), songLyricsExtension},
        {QStringLiteral("lastScan"), lastScan},
        {QStringLiteral("removedSongs"), sortedSetArray(removedSongs)},
        {QStringLiteral("latencyMs"), latencyMs},
        {QStringLiteral("missingSongs"), missingSongs},
        {QStringLiteral("maxAlbumPageSize"), maxAlbumPageSize},
        {QStringLiteral("totalSongs"), totalSongs()},
        {QStringLiteral("totalAlbums"), totalAlbums()},
    };
}

MockResponse FakeNavidrome::handleControl(const MockRequest &request)
{
    const QString endpoint = request.path.mid(QStringLiteral("/__control/").size());
    const auto parseObject = [](const QByteArray &raw, QJsonObject *out) {
        QJsonParseError error;
        const QJsonDocument doc = QJsonDocument::fromJson(raw, &error);
        if (error.error != QJsonParseError::NoError || !doc.isObject()) {
            return false;
        }
        *out = doc.object();
        return true;
    };
    const auto toStringList = [](const QJsonArray &array) {
        QStringList list;
        list.reserve(array.size());
        for (const QJsonValue &value : array) {
            list.append(value.toString());
        }
        return list;
    };

    if (endpoint == QLatin1String("state")) {
        if (request.method == "GET") {
            return jsonResponse(QJsonDocument(controlStateJson()).toJson(QJsonDocument::Compact));
        }
        if (request.method != "POST") {
            return jsonResponse(R"({"error":"Method not allowed"})", 405);
        }
        QJsonObject body;
        if (!parseObject(request.body, &body)) {
            return jsonResponse(R"({"error":"Expected a JSON object"})", 400);
        }
        if (body.contains(QStringLiteral("offline"))) {
            offline = body.value(QStringLiteral("offline")).toBool();
        }
        if (body.contains(QStringLiteral("unreachableMs"))) {
            // The server stops to listen after it has sent this answer, and it listens again on the same port after the time.
            // A request in the time fails with "connection refused", like a server that is down for a while.
            // The 200 ms give the server the time to send this answer first.
            const int milliseconds = body.value(QStringLiteral("unreachableMs")).toInt();
            QTimer::singleShot(200, this, [this, milliseconds]() {
                m_http.stop();
                QTimer::singleShot(milliseconds, this, [this]() { m_http.start(); });
            });
        }
        if (body.contains(QStringLiteral("failingEndpoint"))) {
            failingEndpoint = body.value(QStringLiteral("failingEndpoint")).toString();
        }
        if (body.contains(QStringLiteral("nativeEnabled"))) {
            nativeEnabled = body.value(QStringLiteral("nativeEnabled")).toBool();
        }
        if (body.contains(QStringLiteral("nativeDropsLastSong"))) {
            nativeDropsLastSong = body.value(QStringLiteral("nativeDropsLastSong")).toBool();
        }
        if (body.contains(QStringLiteral("indexBasedQueue"))) {
            indexBasedQueue = body.value(QStringLiteral("indexBasedQueue")).toBool();
        }
        if (body.contains(QStringLiteral("transcodeOffset"))) {
            transcodeOffset = body.value(QStringLiteral("transcodeOffset")).toBool();
        }
        if (body.contains(QStringLiteral("emptyStarred"))) {
            emptyStarred = body.value(QStringLiteral("emptyStarred")).toBool();
        }
        if (body.contains(QStringLiteral("recentAlbumIds"))) {
            recentAlbumIds = toStringList(body.value(QStringLiteral("recentAlbumIds")).toArray());
        }
        if (body.contains(QStringLiteral("frequentAlbumIds"))) {
            frequentAlbumIds = toStringList(body.value(QStringLiteral("frequentAlbumIds")).toArray());
        }
        if (body.contains(QStringLiteral("similarSongsAvailable"))) {
            similarSongsAvailable = body.value(QStringLiteral("similarSongsAvailable")).toBool();
        }
        if (body.contains(QStringLiteral("artistInfoAvailable"))) {
            artistInfoAvailable = body.value(QStringLiteral("artistInfoAvailable")).toBool();
        }
        if (body.contains(QStringLiteral("songLyricsExtension"))) {
            songLyricsExtension = body.value(QStringLiteral("songLyricsExtension")).toBool();
        }
        if (body.contains(QStringLiteral("lastScan"))) {
            lastScan = body.value(QStringLiteral("lastScan")).toString();
        }
        if (body.contains(QStringLiteral("removedSongs"))) {
            const QStringList list = toStringList(body.value(QStringLiteral("removedSongs")).toArray());
            removedSongs = QSet<QString>(list.cbegin(), list.cend());
        }
        if (body.contains(QStringLiteral("serveSongFiles"))) {
            serveSongFiles = body.value(QStringLiteral("serveSongFiles")).toBool();
        }
        if (body.contains(QStringLiteral("rangeSupported"))) {
            rangeSupported = body.value(QStringLiteral("rangeSupported")).toBool();
        }
        if (body.contains(QStringLiteral("songFileBytes"))) {
            defaultSongFileBytes = body.value(QStringLiteral("songFileBytes")).toInteger();
        }
        if (body.contains(QStringLiteral("fileBytesPerSecond"))) {
            fileBytesPerSecond = body.value(QStringLiteral("fileBytesPerSecond")).toInt();
        }
        if (body.contains(QStringLiteral("latencyMs"))) {
            latencyMs = body.value(QStringLiteral("latencyMs")).toInt();
        }
        if (body.contains(QStringLiteral("missingSongs"))) {
            missingSongs = body.value(QStringLiteral("missingSongs")).toInt();
        }
        if (body.contains(QStringLiteral("maxAlbumPageSize"))) {
            maxAlbumPageSize = body.value(QStringLiteral("maxAlbumPageSize")).toInt();
        }
        if (body.contains(QStringLiteral("starredIds"))) {
            const QStringList list = toStringList(body.value(QStringLiteral("starredIds")).toArray());
            starredIds = QSet<QString>(list.cbegin(), list.cend());
        }
        if (body.contains(QStringLiteral("ratings")) && body.value(QStringLiteral("ratings")).isObject()) {
            ratings.clear();
            const QJsonObject map = body.value(QStringLiteral("ratings")).toObject();
            for (auto it = map.constBegin(); it != map.constEnd(); ++it) {
                ratings.insert(it.key(), it.value().toInt());
            }
        }
        if (body.contains(QStringLiteral("playQueue")) && body.value(QStringLiteral("playQueue")).isObject()) {
            const QJsonObject queue = body.value(QStringLiteral("playQueue")).toObject();
            if (queue.contains(QStringLiteral("ids"))) {
                playQueue.ids = toStringList(queue.value(QStringLiteral("ids")).toArray());
            }
            if (queue.contains(QStringLiteral("current"))) {
                playQueue.current = queue.value(QStringLiteral("current")).toInt();
            }
            if (queue.contains(QStringLiteral("position"))) {
                playQueue.position = queue.value(QStringLiteral("position")).toInteger();
            }
            if (queue.contains(QStringLiteral("changed"))) {
                playQueue.changed = queue.value(QStringLiteral("changed")).toString();
            }
            if (queue.contains(QStringLiteral("changedBy"))) {
                playQueue.changedBy = queue.value(QStringLiteral("changedBy")).toString();
            }
        }
        if (body.value(QStringLiteral("clearScrobbles")).toBool()) {
            scrobbles.clear();
        }
        if (body.value(QStringLiteral("clearStreamCalls")).toBool()) {
            streamCalls.clear();
        }
        if (body.value(QStringLiteral("clearAnnotationCalls")).toBool()) {
            annotationCalls.clear();
        }
        if (body.value(QStringLiteral("clearPlayCounts")).toBool()) {
            playCounts.clear();
        }
        return jsonResponse(QJsonDocument(controlStateJson()).toJson(QJsonDocument::Compact));
    }

    if (request.method != "POST") {
        if (endpoint == QLatin1String("clear-hits") || endpoint == QLatin1String("album-song-count")
            || endpoint == QLatin1String("playlist") || endpoint == QLatin1String("remove-playlist")
            || endpoint == QLatin1String("lyrics")) {
            return jsonResponse(R"({"error":"Method not allowed"})", 405);
        }
        return jsonResponse(R"({"error":"Unknown control endpoint"})", 404);
    }

    if (endpoint == QLatin1String("clear-hits")) {
        clearHits();
        return jsonResponse(R"({"ok":true})");
    }

    QJsonObject body;
    if (!parseObject(request.body, &body)) {
        return jsonResponse(R"({"error":"Expected a JSON object"})", 400);
    }

    if (endpoint == QLatin1String("album-song-count")) {
        if (!body.contains(QStringLiteral("artist")) || !body.contains(QStringLiteral("album"))
            || !body.contains(QStringLiteral("count"))) {
            return jsonResponse(R"({"error":"Missing artist, album, or count"})", 400);
        }
        setAlbumSongCount(body.value(QStringLiteral("artist")).toInt(),
                          body.value(QStringLiteral("album")).toInt(),
                          body.value(QStringLiteral("count")).toInt());
        return jsonResponse(R"({"ok":true})");
    }

    if (endpoint == QLatin1String("playlist")) {
        const QString id = body.value(QStringLiteral("id")).toString();
        const QString name = body.value(QStringLiteral("name")).toString();
        if (id.isEmpty() || name.isEmpty()) {
            return jsonResponse(R"({"error":"Missing id or name"})", 400);
        }
        const QString owner = body.contains(QStringLiteral("owner")) ? body.value(QStringLiteral("owner")).toString() : user;
        const bool isPublic = body.value(QStringLiteral("isPublic")).toBool(false);
        const QStringList songIds = toStringList(body.value(QStringLiteral("songIds")).toArray());
        addPlaylist(id, name, owner, isPublic, songIds);
        return jsonResponse(R"({"ok":true})");
    }

    if (endpoint == QLatin1String("remove-playlist")) {
        const QString id = body.value(QStringLiteral("id")).toString();
        if (id.isEmpty()) {
            return jsonResponse(R"({"error":"Missing id"})", 400);
        }
        removePlaylist(id);
        return jsonResponse(R"({"ok":true})");
    }

    if (endpoint == QLatin1String("lyrics")) {
        const QString id = body.value(QStringLiteral("songId")).toString();
        if (body.value(QStringLiteral("clear")).toBool()) {
            if (id.isEmpty()) {
                lyrics.clear();
                extraLyrics.clear();
            } else {
                lyrics.remove(id);
                extraLyrics.remove(id);
            }
            return jsonResponse(R"({"ok":true})");
        }
        if (id.isEmpty()) {
            return jsonResponse(R"({"error":"Missing songId"})", 400);
        }
        FakeLyrics entry;
        entry.synced = body.value(QStringLiteral("synced")).toBool(false);
        entry.offsetMs = body.value(QStringLiteral("offsetMs")).toInteger(0);
        entry.kind = body.value(QStringLiteral("kind")).toString();
        const QJsonArray linesArray = body.value(QStringLiteral("lines")).toArray();
        for (const QJsonValue &lineValue : linesArray) {
            const QJsonObject lineObject = lineValue.toObject();
            entry.lines.append({lineObject.value(QStringLiteral("startMs")).toInteger(0),
                                lineObject.value(QStringLiteral("text")).toString()});
        }
        const QJsonArray cueLinesArray = body.value(QStringLiteral("cueLines")).toArray();
        for (const QJsonValue &cueLineValue : cueLinesArray) {
            const QJsonObject cueLineObject = cueLineValue.toObject();
            FakeCueLine cueLine;
            cueLine.startMs = cueLineObject.value(QStringLiteral("startMs")).toInteger(0);
            cueLine.endMs = cueLineObject.value(QStringLiteral("endMs")).toInteger(0);
            const QJsonArray cuesArray = cueLineObject.value(QStringLiteral("cues")).toArray();
            for (const QJsonValue &cueValue : cuesArray) {
                const QJsonObject cueObject = cueValue.toObject();
                cueLine.cues.append({cueObject.value(QStringLiteral("startMs")).toInteger(0),
                                     cueObject.value(QStringLiteral("endMs")).toInteger(0),
                                     cueObject.value(QStringLiteral("text")).toString()});
            }
            entry.cueLines.append(cueLine);
        }
        if (body.value(QStringLiteral("extra")).toBool(false)) {
            extraLyrics[id].append(entry);
        } else {
            lyrics.insert(id, entry);
        }
        return jsonResponse(R"({"ok":true})");
    }

    return jsonResponse(R"({"error":"Unknown control endpoint"})", 404);
}

MockResponse FakeNavidrome::handleNative(const MockRequest &request)
{
    if (!nativeEnabled) {
        return jsonResponse("404 page not found", 404);
    }
    if (request.path == QLatin1String("/auth/login")) {
        const QJsonObject body = QJsonDocument::fromJson(request.body).object();
        if (body.value(QStringLiteral("username")).toString() != user || body.value(QStringLiteral("password")).toString() != password) {
            return jsonResponse(R"({"error":"Invalid username or password"})", 401);
        }
        m_nativeToken = "jwt-" + QByteArray::number(m_hits.value(request.path));
        const QString salt = QStringLiteral("fakesalt");
        return jsonResponse(QJsonDocument(QJsonObject{{"id", QStringLiteral("user-1")},
                                                      {"isAdmin", false},
                                                      {"name", user},
                                                      {"username", user},
                                                      {"subsonicSalt", salt},
                                                      {"subsonicToken", SubsonicAuth::makeToken(password, salt)},
                                                      {"token", QString::fromLatin1(m_nativeToken)}})
                                .toJson(QJsonDocument::Compact));
    }
    if (request.headers.value("x-nd-authorization") != "Bearer " + m_nativeToken || m_nativeToken.isEmpty()) {
        return jsonResponse(R"({"error":"Not authenticated"})", 401);
    }
    if (request.path != QLatin1String("/api/song")) {
        return jsonResponse("404 page not found", 404);
    }

    // The ids sort as text, like the database of the server sorts them.
    // The records of missing files come first in the list of ids when the request does not filter them.
    const bool onlyPresent = request.query.queryItemValue(QStringLiteral("missing")) == QLatin1String("false");
    QStringList ids;
    ids.reserve(totalSongs() + (onlyPresent ? 0 : missingSongs));
    ids.append(allSongIds());
    for (int i = 0; !onlyPresent && i < missingSongs; ++i) {
        ids.append(QStringLiteral("m%1").arg(i, 6, 10, QLatin1Char('0')));
    }
    std::sort(ids.begin(), ids.end());

    // The real server ignores "_order" and a "_sort" that it does not know. The list stays in the order of the ids.
    const int start = request.query.queryItemValue(QStringLiteral("_start")).toInt();
    const int end = request.query.queryItemValue(QStringLiteral("_end")).toInt();
    if (request.query.queryItemValue(QStringLiteral("_sort")) == QLatin1String("id") && start >= kSortedIdOffsetLimit) {
        return jsonResponse(R"({"error":"ambiguous column name: id"})", 500);
    }
    const int available = nativeDropsLastSong ? ids.size() - 1 : ids.size();
    QJsonArray items;
    for (int i = start; i < std::min(end, available); ++i) {
        const bool missing = ids.at(i).startsWith(QLatin1Char('m'));
        const QStringList parts = missing ? QStringList{QStringLiteral("0"), QStringLiteral("0"), QStringLiteral("0")} : ids.at(i).mid(1).split(QLatin1Char('-'));
        QJsonObject song = songJson(parts.at(0).toInt(), parts.at(1).toInt(), parts.at(2).toInt());
        song.insert(QStringLiteral("id"), ids.at(i));
        song.remove(QStringLiteral("coverArt")); // The native API has no cover art id.
        // The native API has the values of the song with the prefix "rg", and holds no base gain and no fallback gain.
        const QJsonObject gain = song.take(QStringLiteral("replayGain")).toObject();
        for (const char *name : {"trackGain", "albumGain", "trackPeak", "albumPeak"}) {
            if (gain.contains(QLatin1String(name))) {
                QString key = QLatin1String(name);
                key[0] = key[0].toUpper();
                song.insert(QStringLiteral("rg") + key, gain.value(QLatin1String(name)));
            }
        }
        song.insert(QStringLiteral("trackNumber"), song.take(QStringLiteral("track")));
        // The native API names the user state differently, and it lists the state of every song.
        if (song.contains(QStringLiteral("userRating"))) {
            song.insert(QStringLiteral("rating"), song.take(QStringLiteral("userRating")));
        }
        if (song.contains(QStringLiteral("starred"))) {
            song.insert(QStringLiteral("starredAt"), song.take(QStringLiteral("starred")));
        }
        song.insert(QStringLiteral("duration"), songSeconds + 0.44000244140625);
        song.insert(QStringLiteral("missing"), missing);
        song.insert(QStringLiteral("updatedAt"), songUpdatedAt.value(ids.at(i), QString::fromLatin1(kDefaultUpdatedAt)));
        items.append(song);
    }
    MockResponse response = jsonResponse(QJsonDocument(items).toJson(QJsonDocument::Compact));
    response.headers.append({"X-Total-Count", QByteArray::number(ids.size())});
    return response;
}

namespace
{
QJsonObject structuredLyricsJson(const FakeNavidrome::FakeLyrics &entry, bool enhanced)
{
    QJsonArray lines;
    if (!entry.lines.isEmpty()) {
        for (const auto &line : entry.lines) {
            QJsonObject object{{"value", line.second}};
            if (entry.synced) {
                object.insert(QStringLiteral("start"), line.first);
            }
            lines.append(object);
        }
    } else {
        for (const auto &cueLine : entry.cueLines) {
            QString text;
            for (const auto &cue : cueLine.cues) {
                text += cue.text;
            }
            QJsonObject object{{"value", text}};
            if (entry.synced) {
                object.insert(QStringLiteral("start"), cueLine.startMs);
            }
            lines.append(object);
        }
    }

    QJsonObject set{{"lang", QStringLiteral("und")}, {"synced", entry.synced}, {"line", lines}};
    if (!entry.kind.isEmpty()) {
        set.insert(QStringLiteral("kind"), entry.kind);
    }
    if (entry.offsetMs != 0) {
        set.insert(QStringLiteral("offset"), entry.offsetMs);
    }
    if (enhanced && !entry.cueLines.isEmpty()) {
        QJsonArray cueLines;
        for (const auto &cueLine : entry.cueLines) {
            QJsonArray cues;
            for (const auto &cue : cueLine.cues) {
                QJsonObject cueObject{{"value", cue.text}};
                if (entry.synced) {
                    cueObject.insert(QStringLiteral("start"), cue.startMs);
                    if (cue.endMs > 0) {
                        cueObject.insert(QStringLiteral("end"), cue.endMs);
                    }
                }
                cues.append(cueObject);
            }
            QJsonObject lineObject{{"cue", cues}};
            if (entry.synced) {
                lineObject.insert(QStringLiteral("start"), cueLine.startMs);
                if (cueLine.endMs > 0) {
                    lineObject.insert(QStringLiteral("end"), cueLine.endMs);
                }
            }
            cueLines.append(lineObject);
        }
        set.insert(QStringLiteral("cueLine"), cueLines);
    }
    return set;
}
} // namespace

MockResponse FakeNavidrome::handleLyrics(const QString &endpoint, const QUrlQuery &parameters) const
{
    if (endpoint == QLatin1String("getLyricsBySongId")) {
        if (!songLyricsExtension) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Data not found")));
        }
        const QString songIdParam = parameters.queryItemValue(QStringLiteral("id"));
        const auto found = lyrics.constFind(songIdParam);
        const auto extraFound = extraLyrics.constFind(songIdParam);
        if (found == lyrics.cend() && (extraFound == extraLyrics.cend() || extraFound->isEmpty())) {
            // A song without lyrics.
            return jsonResponse(subsonicOk({{"lyricsList", QJsonObject{}}}));
        }
        const bool enhanced = parameters.queryItemValue(QStringLiteral("enhanced")) == QLatin1String("true");
        QJsonArray sets;
        if (found != lyrics.cend()) {
            sets.append(structuredLyricsJson(*found, enhanced));
        }
        if (extraFound != extraLyrics.cend()) {
            for (const FakeLyrics &extra : *extraFound) {
                sets.append(structuredLyricsJson(extra, enhanced));
            }
        }
        return jsonResponse(subsonicOk({{"lyricsList", QJsonObject{{"structuredLyrics", sets}}}}));
    }
    // The old call finds a song by artist and title. It gives plain text and no times.
    const QString artistName = parameters.queryItemValue(QStringLiteral("artist"));
    const QString title = parameters.queryItemValue(QStringLiteral("title"));
    for (int artist = 0; artist < m_artists; ++artist) {
        for (int album = 0; album < m_albumsPerArtist; ++album) {
            for (int song = 0; song < m_songsPerAlbum; ++song) {
                const QJsonObject json = songJson(artist, album, song);
                const auto found = lyrics.constFind(json.value(QStringLiteral("id")).toString());
                if (found == lyrics.cend() || json.value(QStringLiteral("artist")).toString() != artistName || json.value(QStringLiteral("title")).toString() != title) {
                    continue;
                }
                QStringList texts;
                if (!found->lines.isEmpty()) {
                    for (const auto &line : found->lines) {
                        texts.append(line.second);
                    }
                } else {
                    for (const auto &cueLine : found->cueLines) {
                        QString text;
                        for (const auto &cue : cueLine.cues) {
                            text += cue.text;
                        }
                        texts.append(text);
                    }
                }
                return jsonResponse(subsonicOk({{"lyrics", QJsonObject{{"artist", artistName}, {"title", title}, {"value", texts.join(QLatin1Char('\n'))}}}}));
            }
        }
    }
    return jsonResponse(subsonicOk({{"lyrics", QJsonObject{}}}));
}

MockResponse FakeNavidrome::handleSongStream(const MockRequest &request)
{
    const QString id = request.query.queryItemValue(QStringLiteral("id"));
    StreamCall call;
    call.songId = id;
    call.format = request.query.queryItemValue(QStringLiteral("format"));
    call.maxBitRate = request.query.queryItemValue(QStringLiteral("maxBitRate")).toInt();
    call.estimateContentLength = request.query.queryItemValue(QStringLiteral("estimateContentLength")) == QLatin1String("true");
    call.range = QString::fromLatin1(request.headers.value("range"));
    call.ifRange = QString::fromLatin1(request.headers.value("if-range"));
    const auto answer = [this, &call](MockResponse response) {
        call.status = response.status;
        streamCalls.append(call);
        return response;
    };

    if (failNextStreams > 0 || failingSongs.contains(id)) {
        failNextStreams = std::max(0, failNextStreams - 1);
        return answer(jsonResponse("Internal error", 500));
    }
    if (!knows(id) || !id.startsWith(QLatin1Char('s'))) {
        return answer(errorDocument(request, 70, QStringLiteral("Media file not found")));
    }
    if (errorBodySongs.contains(id)) {
        return answer(errorDocument(request, 0, QStringLiteral("Transcoding failed")));
    }

    const bool transcode = call.maxBitRate > 0 || (!call.format.isEmpty() && call.format != QLatin1String("raw"));
    const QString suffix = songSuffixes.value(id, QStringLiteral("flac"));
    const QByteArray original = fileOf(id);
    const QByteArray body = transcode ? transcodeOf(original, call.maxBitRate > 0 ? call.maxBitRate : 320) : original;

    MockResponse response;
    response.contentType = transcode ? contentTypeOf(call.format.isEmpty() ? QStringLiteral("mp3") : call.format) : contentTypeOf(suffix);
    response.body = body;
    response.bytesPerSecond = transcode ? 0 : fileBytesPerSecond;
    if (const auto cut = streamCuts.constFind(id); cut != streamCuts.cend()) {
        response.cutBodyAfter = cut->bytes;
        if (cut->once) {
            streamCuts.remove(id);
        }
    }

    const bool seekable = transcode ? transcodeSeekable : rangeSupported;
    if (transcode && !transcodeSeekable && !call.estimateContentLength) {
        response.unsized = true;
        return answer(response);
    }
    response.headers.append({"Accept-Ranges", QByteArray(seekable ? "bytes" : "none")});
    if (!seekable) {
        return answer(response);
    }
    // A file that the server serves from the disk, like http.ServeContent: Last-Modified, Range, and If-Range.
    const QByteArray lastModified = httpDate(songUpdatedAt.value(id, QString::fromLatin1(kDefaultUpdatedAt)));
    response.headers.append({"Last-Modified", lastModified});
    const QByteArray rangeHeader = request.headers.value("range");
    const QByteArray ifRange = request.headers.value("if-range");
    if (!rangeHeader.startsWith("bytes=") || (!ifRange.isEmpty() && ifRange != lastModified)) {
        return answer(response);
    }
    const QList<QByteArray> bounds = rangeHeader.mid(6).split('-');
    bool ok = false;
    const qint64 first = bounds.value(0).toLongLong(&ok);
    const qint64 total = body.size();
    if (!ok || first < 0 || first >= total || bounds.size() != 2) {
        response.status = 416;
        response.body.clear();
        response.cutBodyAfter = -1;
        response.headers.append({"Content-Range", "bytes */" + QByteArray::number(total)});
        return answer(response);
    }
    const qint64 last = bounds.at(1).isEmpty() ? total - 1 : std::min<qint64>(bounds.at(1).toLongLong(), total - 1);
    response.status = 206;
    response.body = body.mid(first, last - first + 1);
    response.headers.append({"Content-Range", "bytes " + QByteArray::number(first) + '-' + QByteArray::number(last) + '/' + QByteArray::number(total)});
    return answer(response);
}

MockResponse FakeNavidrome::handleSubsonic(const MockRequest &request)
{
    const QString endpoint = request.path.mid(QStringLiteral("/rest/").size());
    // The extension "formPost": a POST request carries the arguments in the body.
    if (offline) {
        return jsonResponse("Service Unavailable", 503);
    }
    const QUrlQuery parameters = request.method == "POST" ? QUrlQuery(QString::fromUtf8(request.body)) : request.query;
    const QString salt = parameters.queryItemValue(QStringLiteral("s"));
    const bool authenticated = parameters.queryItemValue(QStringLiteral("u")) == user && !salt.isEmpty()
        && parameters.queryItemValue(QStringLiteral("t")) == SubsonicAuth::makeToken(password, salt);
    if (!authenticated) {
        return jsonResponse(subsonicFailed(40, QStringLiteral("Wrong username or password")));
    }
    if (endpoint == QLatin1String("star") || endpoint == QLatin1String("unstar") || endpoint == QLatin1String("setRating")) {
        QString call = endpoint + QLatin1Char(' ') + parameters.queryItemValue(QStringLiteral("id"));
        if (endpoint == QLatin1String("setRating")) {
            call += QLatin1Char(' ') + parameters.queryItemValue(QStringLiteral("rating"));
        }
        annotationCalls.append(call);
    }
    if (endpoint == failingEndpoint) {
        return jsonResponse(subsonicFailed(0, QStringLiteral("A generic error")));
    }
    if (endpoint == QLatin1String("scrobble") || endpoint == QLatin1String("star") || endpoint == QLatin1String("unstar") || endpoint == QLatin1String("setRating")) {
        return handleAnnotation(endpoint, parameters);
    }

    if (endpoint == QLatin1String("ping")) {
        return jsonResponse(subsonicOk({}));
    }
    if (endpoint == QLatin1String("getScanStatus")) {
        return jsonResponse(subsonicOk({{"scanStatus",
                                         QJsonObject{{"scanning", false},
                                                     {"count", totalSongs()},
                                                     {"folderCount", m_artists},
                                                     {"lastScan", lastScan},
                                                     {"scanType", QStringLiteral("full")}}}}));
    }
    if (endpoint == QLatin1String("getOpenSubsonicExtensions")) {
        QJsonArray extensions;
        QStringList names{QStringLiteral("formPost"), QStringLiteral("sonicSimilarity")};
        if (songLyricsExtension) {
            names.append(QStringLiteral("songLyrics"));
        }
        if (transcodeOffset) {
            names.append(QStringLiteral("transcodeOffset"));
        }
        if (indexBasedQueue) {
            names.append(QStringLiteral("indexBasedQueue"));
        }
        for (const QString &name : std::as_const(names)) {
            extensions.append(QJsonObject{{"name", name}, {"versions", QJsonArray{1}}});
        }
        MockResponse response = jsonResponse(subsonicOk({{"openSubsonicExtensions", extensions}}));
        response.delayMs = extensionsDelayMs;
        return response;
    }
    if (endpoint == QLatin1String("getLyricsBySongId") || endpoint == QLatin1String("getLyrics")) {
        MockResponse response = handleLyrics(endpoint, parameters);
        response.delayMs = lyricsDelayMs;
        return response;
    }
    if (endpoint == QLatin1String("getArtists")) {
        QJsonArray artists;
        for (int i = 0; i < m_artists; ++i) {
            artists.append(artistJson(i));
        }
        const QJsonObject content{{"ignoredArticles", QString(QStringLiteral("The El La Los Las Le Les"))},
                                  {"lastModified", static_cast<qint64>(1'793'000'000'000)},
                                  {"index", QJsonArray{QJsonObject{{"name", "A"}, {"artist", artists}}}}};
        return jsonResponse(subsonicOk({{"artists", content}}));
    }
    if (endpoint == QLatin1String("getAlbumList2")) {
        const QString type = request.query.queryItemValue(QStringLiteral("type"));
        const int size = std::min(request.query.queryItemValue(QStringLiteral("size")).toInt(), maxAlbumPageSize);
        const int offset = request.query.queryItemValue(QStringLiteral("offset")).toInt();
        albumListCalls.append(QStringLiteral("%1 %2 %3").arg(type).arg(size).arg(offset));
        QJsonArray albums;
        if (type == QLatin1String("recent") || type == QLatin1String("frequent")) {
            // The ids of the list are album ids of the form "al<artist>-<album>". An id that is not known gives no album.
            const QStringList &ids = type == QLatin1String("recent") ? recentAlbumIds : frequentAlbumIds;
            for (int i = offset; i < std::min<int>(offset + size, ids.size()); ++i) {
                if (knows(ids.at(i))) {
                    const QStringList parts = ids.at(i).mid(2).split(QLatin1Char('-'));
                    albums.append(albumJson(parts.at(0).toInt(), parts.at(1).toInt()));
                }
            }
        } else if (type == QLatin1String("newest") || type == QLatin1String("random")) {
            // The newest album is the last one that the generator made. The random list starts at another place for each call.
            const int start = type == QLatin1String("newest") ? 0 : (m_randomAlbumCalls++ * 7) % std::max(1, totalAlbums());
            for (int i = offset; i < std::min(offset + size, totalAlbums()); ++i) {
                const int index = type == QLatin1String("newest") ? totalAlbums() - 1 - i : (start + i) % totalAlbums();
                albums.append(albumJson(index / m_albumsPerArtist, index % m_albumsPerArtist));
            }
        } else {
            for (int i = offset; i < std::min(offset + size, totalAlbums()); ++i) {
                albums.append(albumJson(i / m_albumsPerArtist, i % m_albumsPerArtist));
            }
        }
        return jsonResponse(subsonicOk({{"albumList2", withList({}, QStringLiteral("album"), albums)}}));
    }
    if (endpoint == QLatin1String("getArtistInfo2")) {
        const QString id = request.query.queryItemValue(QStringLiteral("id"));
        const int count = request.query.queryItemValue(QStringLiteral("count")).toInt();
        artistInfoCalls.append(QStringLiteral("%1 %2").arg(id).arg(count));
        if (!knows(id) || !id.startsWith(QLatin1String("ar"))) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Artist not found")));
        }
        QJsonObject info;
        if (artistInfoAvailable) {
            const int artist = id.mid(2).toInt();
            const QString name = QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'));
            QString biography = artistBiography;
            if (biography.isEmpty()) {
                biography = QStringLiteral("<b>%1</b> is a band that the fake server made up. ").arg(name).repeated(12)
                    + QStringLiteral("<a href=\"https://www.last.fm/music/%1\" rel=\"nofollow\">Read more on Last.fm</a>").arg(name);
            }
            info.insert(QStringLiteral("biography"), biography);
            info.insert(QStringLiteral("musicBrainzId"), QStringLiteral("00000000-0000-4000-8000-%1").arg(artist, 12, 10, QLatin1Char('0')));
            info.insert(QStringLiteral("lastFmUrl"), QStringLiteral("https://www.last.fm/music/%1").arg(name));
            QList<int> similar = similarArtists.value(artist);
            if (!similarArtists.contains(artist)) {
                similar = {(artist + 1) % m_artists, (artist + 2) % m_artists};
            }
            QJsonArray artists;
            for (int i = 0; i < similar.size() && i < count; ++i) {
                artists.append(artistJson(similar.at(i)));
            }
            info = withList(info, QStringLiteral("similarArtist"), artists);
        }
        return jsonResponse(subsonicOk({{"artistInfo2", info}}));
    }
    if (endpoint == QLatin1String("getAlbum")) {
        const QStringList parts = request.query.queryItemValue(QStringLiteral("id")).mid(2).split(QLatin1Char('-'));
        if (parts.size() != 2) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Album not found")));
        }
        const int artist = parts.at(0).toInt();
        const int album = parts.at(1).toInt();
        QJsonArray songs;
        for (int i = 0; i < songsInAlbum(artist, album); ++i) {
            if (!removedSongs.contains(songId(artist, album, i))) {
                songs.append(songJson(artist, album, i));
            }
        }
        QJsonObject albumObject = albumJson(artist, album);
        albumObject.insert(QStringLiteral("song"), songs);
        return jsonResponse(subsonicOk({{"album", albumObject}}));
    }
    if (endpoint == QLatin1String("getGenres")) {
        QJsonArray genres{QJsonObject{{"value", "Rock"}, {"songCount", totalSongs() / 2}, {"albumCount", totalAlbums() / 2}},
                          QJsonObject{{"value", "Pop"}, {"songCount", totalSongs() / 2}, {"albumCount", totalAlbums() / 2}}};
        for (int i = 0; i < extraGenres; ++i) {
            genres.append(QJsonObject{{"value", QStringLiteral("Genre %1").arg(i, 4, 10, QLatin1Char('0'))}, {"songCount", 1}, {"albumCount", 1}});
        }
        return jsonResponse(subsonicOk({{"genres", withList({}, QStringLiteral("genre"), genres)}}));
    }
    if (endpoint == QLatin1String("getPlaylists")) {
        QJsonArray playlists;
        for (const StoredPlaylist &playlist : std::as_const(m_playlists)) {
            playlists.append(playlistJson(playlist, false));
        }
        return jsonResponse(subsonicOk({{"playlists", withList({}, QStringLiteral("playlist"), playlists)}}));
    }
    if (endpoint == QLatin1String("getPlaylist")) {
        const StoredPlaylist *playlist = findPlaylist(parameters.queryItemValue(QStringLiteral("id")));
        if (!playlist) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Playlist not found")));
        }
        return jsonResponse(subsonicOk({{"playlist", playlistJson(*playlist, true)}}));
    }
    if (endpoint == QLatin1String("createPlaylist")) {
        const QString playlistId = parameters.queryItemValue(QStringLiteral("playlistId"));
        const QString name = parameters.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded);
        const QStringList songIds = parameters.allQueryItemValues(QStringLiteral("songId"));
        if (!playlistId.isEmpty()) {
            StoredPlaylist *playlist = findPlaylist(playlistId);
            if (!playlist) {
                return jsonResponse(subsonicFailed(70, QStringLiteral("Playlist not found")));
            }
            if (parameters.hasQueryItem(QStringLiteral("name"))) {
                playlist->name = name;
            }
            playlist->songIds = songIds;
            return jsonResponse(subsonicOk({{"playlist", playlistJson(*playlist, true)}}));
        }
        if (name.isEmpty()) {
            return jsonResponse(subsonicFailed(10, QStringLiteral("Required parameter is missing: name")));
        }
        const QString id = QStringLiteral("p%1").arg(m_nextPlaylistId++);
        m_playlists.append({id, name, user, false, songIds});
        return jsonResponse(subsonicOk({{"playlist", playlistJson(m_playlists.constLast(), true)}}));
    }
    if (endpoint == QLatin1String("updatePlaylist")) {
        StoredPlaylist *playlist = findPlaylist(parameters.queryItemValue(QStringLiteral("playlistId")));
        if (!playlist) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Playlist not found")));
        }
        if (parameters.hasQueryItem(QStringLiteral("name"))) {
            playlist->name = parameters.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded);
        }
        if (parameters.hasQueryItem(QStringLiteral("public"))) {
            playlist->isPublic = parameters.queryItemValue(QStringLiteral("public")) == QLatin1String("true");
        }
        QList<int> indexes;
        for (const QString &value : parameters.allQueryItemValues(QStringLiteral("songIndexToRemove"))) {
            bool ok = false;
            const int index = value.toInt(&ok);
            if (ok && index >= 0 && index < playlist->songIds.size() && !indexes.contains(index)) {
                indexes.append(index);
            }
        }
        std::sort(indexes.begin(), indexes.end(), std::greater<int>());
        for (int index : indexes) {
            playlist->songIds.removeAt(index);
        }
        playlist->songIds.append(parameters.allQueryItemValues(QStringLiteral("songIdToAdd")));
        return jsonResponse(subsonicOk({}));
    }
    if (endpoint == QLatin1String("deletePlaylist")) {
        const QString id = parameters.queryItemValue(QStringLiteral("id"));
        for (qsizetype i = 0; i < m_playlists.size(); ++i) {
            if (m_playlists.at(i).id == id) {
                m_playlists.removeAt(i);
                return jsonResponse(subsonicOk({}));
            }
        }
        return jsonResponse(subsonicFailed(70, QStringLiteral("Playlist not found")));
    }
    if (endpoint == QLatin1String("getStarred2")) {
        if (emptyStarred) {
            return jsonResponse(subsonicOk({{"starred2", QJsonObject{}}}));
        }
        QJsonObject starred;
        QJsonArray songs;
        QJsonArray albums;
        QJsonArray artists;
        // The set has no order. Sort the ids so that the answer is stable.
        QStringList ids(starredIds.cbegin(), starredIds.cend());
        ids.sort();
        for (const QString &id : std::as_const(ids)) {
            if (!knows(id)) {
                continue;
            }
            const QStringList parts = id.mid(id.startsWith(QLatin1Char('s')) ? 1 : 2).split(QLatin1Char('-'));
            if (id.startsWith(QLatin1Char('s'))) {
                songs.append(songJson(parts.at(0).toInt(), parts.at(1).toInt(), parts.at(2).toInt()));
            } else if (id.startsWith(QLatin1String("al"))) {
                QJsonObject album = albumJson(parts.at(0).toInt(), parts.at(1).toInt());
                album.insert(QStringLiteral("starred"), QStringLiteral("2026-10-02T00:00:00Z"));
                albums.append(album);
            } else {
                QJsonObject artist = artistJson(parts.at(0).toInt());
                artist.insert(QStringLiteral("starred"), QStringLiteral("2026-10-03T00:00:00Z"));
                artists.append(artist);
            }
        }
        starred = withList(starred, QStringLiteral("song"), songs);
        starred = withList(starred, QStringLiteral("album"), albums);
        starred = withList(starred, QStringLiteral("artist"), artists);
        return jsonResponse(subsonicOk({{"starred2", starred}}));
    }
    if (endpoint == QLatin1String("search3")) {
        return handleSearch(request.query);
    }
    if (endpoint == QLatin1String("getSong")) {
        const QString id = parameters.queryItemValue(QStringLiteral("id"));
        if (!knows(id) || !id.startsWith(QLatin1Char('s'))) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Song not found")));
        }
        const QStringList parts = id.mid(1).split(QLatin1Char('-'));
        return jsonResponse(subsonicOk({{"song", songJson(parts.at(0).toInt(), parts.at(1).toInt(), parts.at(2).toInt())}}));
    }
    if (endpoint == QLatin1String("getSimilarSongs2") || endpoint == QLatin1String("getRandomSongs")) {
        // Navidrome answers an empty element when it has no similar songs. "Random" here is the last songs first.
        const bool similar = endpoint == QLatin1String("getSimilarSongs2");
        const int wanted = parameters.queryItemValue(similar ? QStringLiteral("count") : QStringLiteral("size")).toInt();
        if (similar) {
            similarSongsCalls.append(QStringLiteral("%1 %2").arg(parameters.queryItemValue(QStringLiteral("id"))).arg(wanted));
        }
        QJsonArray songs;
        for (int i = totalSongs() - 1; i >= 0 && songs.size() < wanted && (!similar || similarSongsAvailable); --i) {
            const int perArtist = m_albumsPerArtist * m_songsPerAlbum;
            songs.append(songJson(i / perArtist, (i % perArtist) / m_songsPerAlbum, i % m_songsPerAlbum));
        }
        QJsonObject list;
        if (!songs.isEmpty()) {
            list.insert(QStringLiteral("song"), songs);
        }
        return jsonResponse(subsonicOk({{similar ? "similarSongs2" : "randomSongs", list}}));
    }
    if (endpoint.endsWith(QLatin1String("PlayQueue")) || endpoint.endsWith(QLatin1String("PlayQueueByIndex"))) {
        return handlePlayQueue(endpoint, parameters);
    }
    if (endpoint == QLatin1String("getBookmarks") || endpoint == QLatin1String("createBookmark") || endpoint == QLatin1String("deleteBookmark")) {
        return handleBookmarks(endpoint, parameters);
    }
    if (endpoint == QLatin1String("getInternetRadioStations") || endpoint == QLatin1String("createInternetRadioStation")
        || endpoint == QLatin1String("updateInternetRadioStation") || endpoint == QLatin1String("deleteInternetRadioStation")) {
        return handleInternetRadio(endpoint, parameters);
    }
    if (endpoint == QLatin1String("stream") && serveSongFiles) {
        return handleSongStream(request);
    }
    if (endpoint == QLatin1String("stream")) {
        StreamCall call;
        call.songId = request.query.queryItemValue(QStringLiteral("id"));
        call.format = request.query.queryItemValue(QStringLiteral("format"));
        call.maxBitRate = request.query.queryItemValue(QStringLiteral("maxBitRate")).toInt();
        streamCalls.append(call);
        if (streamData.isEmpty()) {
            return errorDocument(request, 70, QStringLiteral("Media file not found"));
        }
        MockResponse response;
        if (streamUnsized) {
            response.contentType = "audio/mpeg";
            // A transcoder starts at the offset, and the answer is not seekable: it refuses a byte range.
            response.body = silentMp3WithoutStart(streamData, request.query.queryItemValue(QStringLiteral("timeOffset")).toInt());
            response.unsized = true;
            response.bytesPerSecond = streamBytesPerSecond;
            return response;
        }
        response.contentType = "audio/wav";
        response.body = wavWithoutStart(streamData, request.query.queryItemValue(QStringLiteral("timeOffset")).toInt());
        return response;
    }
    if (endpoint == QLatin1String("getCoverArt")) {
        const QString id = request.query.queryItemValue(QStringLiteral("id"));
        if (id.isEmpty() || id.startsWith(QLatin1String("none"))) {
            // The real server answers an error for cover art with the HTTP status 200 and an error document.
            const QString message = id.isEmpty() ? QStringLiteral("Missing required parameter \"id\"") : QStringLiteral("Artwork not found");
            const int code = id.isEmpty() ? 10 : 70;
            return errorDocument(request, code, message);
        }
        MockResponse response;
        response.contentType = "image/png";
        if (coverImages.contains(id)) {
            response.body = coverImages.value(id);
            return response;
        }
        // A PNG of one pixel.
        response.body = QByteArray::fromBase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==");
        return response;
    }
    return jsonResponse(subsonicFailed(70, QStringLiteral("The endpoint is not known")));
}
} // namespace Flutterplay::Testing
