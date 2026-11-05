// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "testing/mockhttpserver.h"

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>

#include <optional>

namespace Araeplay::Testing
{
/// A fake server that answers like a Navidrome server, with a generated library.
/// The answers follow the OpenSubsonic documentation and the source of Navidrome v0.64.2.
/// No real server has checked them.
///
/// Library: A artists, each with B albums, each with C songs. The ids are "ar<i>", "al<i>-<j>", "s<i>-<j>-<k>".
class FakeNavidrome : public QObject
{
    Q_OBJECT

public:
    /// With "useTls" the server speaks HTTPS with the self-signed test certificate.
    FakeNavidrome(int artists, int albumsPerArtist, int songsPerAlbum, bool useTls = false, QObject *parent = nullptr);

    bool start();
    QUrl url() const
    {
        return m_http.url();
    }

    const QString user = QStringLiteral("ann");
    const QString password = QStringLiteral("correct horse");

    // Settings that tests can change.
    QString lastScan = QStringLiteral("2026-11-01T10:20:30.123456789Z"); ///< The server writes nanoseconds. Compare it as text.
    bool nativeEnabled = true; ///< When false, the native API answers 404.
    bool nativeDropsLastSong = false; ///< The native song list has one item less than its X-Total-Count says.
    QString failingEndpoint; ///< An OpenSubsonic endpoint (for example "getAlbum") that answers with an API error.
    int maxAlbumPageSize = 500;
    bool messyGenres = false; ///< Genre texts differ in case from the genre list, and some albums have no genre.
    int extraGenres = 0; ///< The number of genres that the genre list holds in addition to "Rock" and "Pop".
    bool emptyStarred = false; ///< The list of starred items is empty.
    bool indexBasedQueue = true; ///< The extension list has "indexBasedQueue" and the ByIndex endpoints answer.
    QByteArray streamData; ///< The body of the "stream" endpoint. The endpoint answers with an error when it is empty.
    /// Like Navidrome without Last.fm: getSimilarSongs2 answers with an empty list. When true, it answers with songs.
    bool similarSongsAvailable = false;
    int missingSongs = 0; ///< The number of records of missing files. Only a request without "missing=false" lists them.

    /// The play queue that the server stores for the user. A test can set it before a client reads it.
    struct StoredPlayQueue {
        QStringList ids;
        int current = 0;
        qint64 position = 0;
        QString changed;
        QString changedBy;
    };
    StoredPlayQueue playQueue;
    int playQueueSaves = 0; ///< The number of successful save calls.

    /// The ReplayGain values of a generated song. A song has none when its index in the album, plus 1, is a multiple of 4.
    /// Then the song has the empty object "replayGain" (OpenSubsonic: the object must be there, and a missing value is left out).
    /// The Subsonic answers hold "baseGain" and "fallbackGain" too. The native answers hold only the four values with the prefix "rg".
    struct ReplayGain {
        double trackGain;
        double albumGain;
        double trackPeak;
        double albumPeak;
    };
    static std::optional<ReplayGain> replayGainOf(int album, int song);
    static constexpr double kFallbackGain = -8.0;

    int totalAlbums() const
    {
        return m_artists * m_albumsPerArtist;
    }
    int totalSongs() const
    {
        return totalAlbums() * m_songsPerAlbum;
    }

    /// The number of requests for a path, for example "/rest/getAlbum".
    int hits(const QString &path) const
    {
        return m_hits.value(path);
    }
    void clearHits()
    {
        m_hits.clear();
    }

    MockHttpServer &http()
    {
        return m_http;
    }

private:
    /// The native API fails for an offset from here with "_sort=id".
    static constexpr int kSortedIdOffsetLimit = 99999;

    MockResponse handle(const MockRequest &request);
    MockResponse handleNative(const MockRequest &request);
    MockResponse handleSubsonic(const MockRequest &request);
    QString genreOf(int album) const;
    QJsonObject songJson(int artist, int album, int song) const;
    /// The song with an id of the form "s<artist>-<album>-<song>". An empty object for any other id.
    QJsonObject songJsonById(const QString &id) const;
    /// search3: the artists, albums, and songs whose name or title holds the query.
    MockResponse handleSearch(const QUrlQuery &parameters);
    MockResponse handlePlayQueue(const QString &endpoint, const QUrlQuery &parameters);
    QJsonObject albumJson(int artist, int album) const;
    QJsonObject artistJson(int artist) const;
    QByteArray subsonicOk(const QJsonObject &content) const;
    QByteArray subsonicFailed(int code, const QString &message) const;
    /// An error answer with the HTTP status 200: JSON when the request asks for "f=json", XML otherwise.
    MockResponse errorDocument(const MockRequest &request, int code, const QString &message) const;

    int m_artists;
    int m_albumsPerArtist;
    int m_songsPerAlbum;
    MockHttpServer m_http;
    QHash<QString, int> m_hits;
    QByteArray m_nativeToken;
};
} // namespace Araeplay::Testing
