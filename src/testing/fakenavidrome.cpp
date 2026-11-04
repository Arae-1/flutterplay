// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/fakenavidrome.h"

#include "core/api/subsonicauth.h"

#include <QJsonDocument>

#include <algorithm>

namespace Araeplay::Testing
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

QString songId(int artist, int album, int song)
{
    return QStringLiteral("s%1-%2-%3").arg(artist).arg(album).arg(song);
}
} // namespace

FakeNavidrome::FakeNavidrome(int artists, int albumsPerArtist, int songsPerAlbum, bool useTls, QObject *parent)
    : QObject(parent)
    , m_artists(artists)
    , m_albumsPerArtist(albumsPerArtist)
    , m_songsPerAlbum(songsPerAlbum)
    , m_http(useTls)
{
    m_http.setHandler([this](const MockRequest &request) {
        return handle(request);
    });
}

bool FakeNavidrome::start()
{
    return m_http.start();
}

QJsonObject FakeNavidrome::artistJson(int artist) const
{
    return QJsonObject{{"id", QStringLiteral("ar%1").arg(artist)},
                       {"name", QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'))},
                       {"albumCount", m_albumsPerArtist},
                       {"coverArt", QStringLiteral("ar-ar%1").arg(artist)}};
}

QJsonObject FakeNavidrome::albumJson(int artist, int album) const
{
    return QJsonObject{{"id", QStringLiteral("al%1-%2").arg(artist).arg(album)},
                       {"name", QStringLiteral("Album %1-%2").arg(artist, 4, 10, QLatin1Char('0')).arg(album)},
                       {"artist", QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'))},
                       {"artistId", QStringLiteral("ar%1").arg(artist)},
                       {"year", 1990 + album},
                       {"genre", album % 2 == 0 ? QStringLiteral("Rock") : QStringLiteral("Pop")},
                       {"songCount", m_songsPerAlbum},
                       {"duration", m_songsPerAlbum * 200},
                       {"coverArt", QStringLiteral("al-al%1-%2").arg(artist).arg(album)},
                       {"created", QStringLiteral("2026-%1-01T00:00:00Z").arg(1 + (artist + album) % 9, 2, 10, QLatin1Char('0'))}};
}

QJsonObject FakeNavidrome::songJson(int artist, int album, int song) const
{
    return QJsonObject{{"id", songId(artist, album, song)},
                       {"title", QStringLiteral("Song %1-%2-%3").arg(artist, 4, 10, QLatin1Char('0')).arg(album).arg(song, 2, 10, QLatin1Char('0'))},
                       {"albumId", QStringLiteral("al%1-%2").arg(artist).arg(album)},
                       {"album", QStringLiteral("Album %1-%2").arg(artist, 4, 10, QLatin1Char('0')).arg(album)},
                       {"artistId", QStringLiteral("ar%1").arg(artist)},
                       {"artist", QStringLiteral("Artist %1").arg(artist, 4, 10, QLatin1Char('0'))},
                       {"track", song + 1},
                       {"discNumber", 1},
                       {"duration", 200},
                       {"year", 1990 + album},
                       {"genre", album % 2 == 0 ? QStringLiteral("Rock") : QStringLiteral("Pop")},
                       {"suffix", QStringLiteral("flac")},
                       {"bitRate", 900},
                       {"size", 30'000'000},
                       {"path", QStringLiteral("a/b/c.flac")},
                       {"coverArt", QString(QStringLiteral("mf-") + songId(artist, album, song))}};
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
    m_hits[request.path]++;
    if (request.path.startsWith(QLatin1String("/rest/"))) {
        return handleSubsonic(request);
    }
    return handleNative(request);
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
        return jsonResponse(QJsonDocument(QJsonObject{{"token", QString::fromLatin1(m_nativeToken)}, {"username", user}}).toJson(QJsonDocument::Compact));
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
    for (int artist = 0; artist < m_artists; ++artist) {
        for (int album = 0; album < m_albumsPerArtist; ++album) {
            for (int song = 0; song < m_songsPerAlbum; ++song) {
                ids.append(songId(artist, album, song));
            }
        }
    }
    for (int i = 0; !onlyPresent && i < missingSongs; ++i) {
        ids.append(QStringLiteral("m%1").arg(i, 6, 10, QLatin1Char('0')));
    }
    std::sort(ids.begin(), ids.end());

    const int start = request.query.queryItemValue(QStringLiteral("_start")).toInt();
    const int end = request.query.queryItemValue(QStringLiteral("_end")).toInt();
    const int available = nativeDropsLastSong ? ids.size() - 1 : ids.size();
    QJsonArray items;
    for (int i = start; i < std::min(end, available); ++i) {
        const bool missing = ids.at(i).startsWith(QLatin1Char('m'));
        const QStringList parts = missing ? QStringList{QStringLiteral("0"), QStringLiteral("0"), QStringLiteral("0")} : ids.at(i).mid(1).split(QLatin1Char('-'));
        QJsonObject song = songJson(parts.at(0).toInt(), parts.at(1).toInt(), parts.at(2).toInt());
        song.insert(QStringLiteral("id"), ids.at(i));
        song.remove(QStringLiteral("coverArt")); // The native API has no cover art id.
        song.insert(QStringLiteral("trackNumber"), song.take(QStringLiteral("track")));
        song.insert(QStringLiteral("missing"), missing);
        items.append(song);
    }
    MockResponse response = jsonResponse(QJsonDocument(items).toJson(QJsonDocument::Compact));
    response.headers.append({"X-Total-Count", QByteArray::number(ids.size())});
    return response;
}

MockResponse FakeNavidrome::handleSubsonic(const MockRequest &request)
{
    const QString endpoint = request.path.mid(QStringLiteral("/rest/").size());
    const QString salt = request.query.queryItemValue(QStringLiteral("s"));
    const bool authenticated = request.query.queryItemValue(QStringLiteral("u")) == user && !salt.isEmpty()
        && request.query.queryItemValue(QStringLiteral("t")) == SubsonicAuth::makeToken(password, salt);
    if (!authenticated) {
        return jsonResponse(subsonicFailed(40, QStringLiteral("Wrong username or password")));
    }
    if (endpoint == failingEndpoint) {
        return jsonResponse(subsonicFailed(0, QStringLiteral("A generic error")));
    }

    if (endpoint == QLatin1String("ping")) {
        return jsonResponse(subsonicOk({}));
    }
    if (endpoint == QLatin1String("getScanStatus")) {
        return jsonResponse(subsonicOk({{"scanStatus", QJsonObject{{"scanning", false}, {"count", totalSongs()}, {"lastScan", lastScan}}}}));
    }
    if (endpoint == QLatin1String("getArtists")) {
        QJsonArray artists;
        for (int i = 0; i < m_artists; ++i) {
            artists.append(artistJson(i));
        }
        return jsonResponse(subsonicOk({{"artists", QJsonObject{{"index", QJsonArray{QJsonObject{{"name", "A"}, {"artist", artists}}}}}}}));
    }
    if (endpoint == QLatin1String("getAlbumList2")) {
        const int size = std::min(request.query.queryItemValue(QStringLiteral("size")).toInt(), maxAlbumPageSize);
        const int offset = request.query.queryItemValue(QStringLiteral("offset")).toInt();
        QJsonArray albums;
        for (int i = offset; i < std::min(offset + size, totalAlbums()); ++i) {
            albums.append(albumJson(i / m_albumsPerArtist, i % m_albumsPerArtist));
        }
        return jsonResponse(subsonicOk({{"albumList2", QJsonObject{{"album", albums}}}}));
    }
    if (endpoint == QLatin1String("getAlbum")) {
        const QStringList parts = request.query.queryItemValue(QStringLiteral("id")).mid(2).split(QLatin1Char('-'));
        if (parts.size() != 2) {
            return jsonResponse(subsonicFailed(70, QStringLiteral("Album not found")));
        }
        const int artist = parts.at(0).toInt();
        const int album = parts.at(1).toInt();
        QJsonArray songs;
        for (int i = 0; i < m_songsPerAlbum; ++i) {
            songs.append(songJson(artist, album, i));
        }
        QJsonObject albumObject = albumJson(artist, album);
        albumObject.insert(QStringLiteral("song"), songs);
        return jsonResponse(subsonicOk({{"album", albumObject}}));
    }
    if (endpoint == QLatin1String("getGenres")) {
        return jsonResponse(subsonicOk({{"genres", QJsonObject{{"genre",
                                                                 QJsonArray{QJsonObject{{"value", "Rock"}, {"songCount", totalSongs() / 2}, {"albumCount", totalAlbums() / 2}},
                                                                            QJsonObject{{"value", "Pop"}, {"songCount", totalSongs() / 2}, {"albumCount", totalAlbums() / 2}}}}}}}));
    }
    if (endpoint == QLatin1String("getPlaylists")) {
        return jsonResponse(subsonicOk({{"playlists",
                                         QJsonObject{{"playlist",
                                                      QJsonArray{QJsonObject{{"id", "p1"}, {"name", "Favourites mix"}, {"owner", user}, {"public", false}, {"songCount", 2}, {"duration", 400}},
                                                                 QJsonObject{{"id", "p2"}, {"name", "Empty"}, {"owner", user}, {"public", true}, {"songCount", 0}, {"duration", 0}}}}}}}));
    }
    if (endpoint == QLatin1String("getPlaylist")) {
        const bool first = request.query.queryItemValue(QStringLiteral("id")) == QLatin1String("p1");
        QJsonObject playlist{{"id", first ? "p1" : "p2"}, {"name", first ? "Favourites mix" : "Empty"}, {"owner", user}};
        if (first) {
            playlist.insert(QStringLiteral("entry"), QJsonArray{songJson(0, 0, 1), songJson(0, 0, 0)});
        }
        return jsonResponse(subsonicOk({{"playlist", playlist}}));
    }
    if (endpoint == QLatin1String("getStarred2")) {
        QJsonObject song = songJson(0, 0, 0);
        song.insert(QStringLiteral("starred"), QStringLiteral("2026-10-01T00:00:00Z"));
        QJsonObject album = albumJson(0, 0);
        album.insert(QStringLiteral("starred"), QStringLiteral("2026-10-02T00:00:00Z"));
        return jsonResponse(subsonicOk({{"starred2", QJsonObject{{"song", QJsonArray{song}}, {"album", QJsonArray{album}}}}}));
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
        // A PNG of one pixel.
        response.body = QByteArray::fromBase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==");
        return response;
    }
    return jsonResponse(subsonicFailed(70, QStringLiteral("The endpoint is not known")));
}
} // namespace Araeplay::Testing
