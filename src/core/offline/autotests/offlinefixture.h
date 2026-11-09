// SPDX-License-Identifier: GPL-3.0-or-later
// The parts that the tests of the offline cache share: a fake server, a library in memory, and the clients.
#pragma once

#include "core/api/httptransport.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "core/lyrics/lrclibclient.h"
#include "core/lyrics/lyricsservice.h"
#include "core/offline/offlinestorage.h"
#include "core/offline/offlinestore.h"
#include "testing/fakenavidrome.h"

#include <QElapsedTimer>
#include <QFile>
#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <functional>
#include <memory>
#include <optional>

namespace Araeplay::OfflineTesting
{
inline QStringList list(std::initializer_list<const char *> items)
{
    QStringList result;
    for (const char *item : items) {
        result.append(QString::fromLatin1(item));
    }
    return result;
}

/// Wait until the condition is true. The time-out is long, because the test shall not depend on the speed of the computer.
inline bool waitFor(const std::function<bool()> &condition, int timeoutMs = 60'000)
{
    QElapsedTimer timer;
    timer.start();
    while (!condition() && timer.elapsed() < timeoutMs) {
        QTest::qWait(5);
    }
    return condition();
}

class Fixture
{
public:
    explicit Fixture(int songsPerAlbum = 3, int albums = 1)
        : server(1, albums, songsPerAlbum)
        , transport(&network)
    {
        server.serveSongFiles = true;
        m_started = server.start();
        client = std::make_unique<SubsonicClient>(ServerProfile{server.url(), server.user}, server.password, &transport);
        lyrics.setClient(client.get());
        QEventLoop loop;
        client->detectCapabilities(&probe, [&loop]() {
            loop.quit();
        });
        loop.exec();
        library.open(QStringLiteral(":memory:"), &probe, [&loop](QString error) {
            if (!error.isEmpty()) {
                qWarning() << error;
            }
            loop.quit();
        });
        loop.exec();
    }

    bool started() const
    {
        return m_started;
    }

    /// The folder of the offline files.
    QString root() const
    {
        return dir.filePath(QStringLiteral("offline"));
    }

    static QString profileId()
    {
        return QStringLiteral("profile-1");
    }

    OfflineStorage storage() const
    {
        return OfflineStorage(root(), profileId());
    }

    /// Run a job on the database thread and wait for the result.
    template<typename R>
    R read(std::function<R(LibraryStore &)> job)
    {
        std::optional<R> result;
        library.run<R>(std::move(job), &probe, [&result](R value) {
            result = std::move(value);
        });
        waitFor([&result]() {
            return result.has_value();
        });
        return result.value_or(R());
    }

    template<typename R>
    R offline(std::function<R(OfflineStore &)> job)
    {
        return read<R>([job = std::move(job)](LibraryStore &library) {
            OfflineStore store(library);
            return job(store);
        });
    }

    std::optional<OfflineFile> file(const QString &songId)
    {
        return offline<std::optional<OfflineFile>>([songId](OfflineStore &store) {
            return store.file(songId);
        });
    }

    /// The song as the server has it, in the form that the library cache holds.
    Song songOf(const QString &id) const
    {
        Song song;
        song.id = id;
        song.title = QStringLiteral("Title ") + id;
        song.albumId = QStringLiteral("al0-0");
        song.albumName = QStringLiteral("Album");
        song.artistId = QStringLiteral("ar0");
        song.artistName = QStringLiteral("Artist");
        song.suffix = server.songSuffixes.value(id, QStringLiteral("flac"));
        song.size = server.songSizes.value(id, 30'000'000);
        song.durationMs = 200'000;
        song.coverArtId = QStringLiteral("mf-") + id;
        song.updatedAt = server.songUpdatedAt.value(id, QString::fromLatin1(Testing::FakeNavidrome::kDefaultUpdatedAt));
        return song;
    }

    /// Put the songs in the library cache and pin them as one album.
    void pinAlbum(const QStringList &songIds, const QString &albumId = QStringLiteral("al0-0"))
    {
        QList<Song> songs;
        for (const QString &id : songIds) {
            songs.append(songOf(id));
        }
        QVERIFY(read<bool>([songs](LibraryStore &store) {
            return store.upsertSongs(songs, 1);
        }));
        QVERIFY(offline<bool>([=](OfflineStore &store) {
            return store.pin(PinKind::Album, albumId, QStringLiteral("Album"), QStringLiteral("al-") + albumId, songIds);
        }));
    }

    /// The songs of the fake server: s0-0-0, s0-0-1, and so on.
    static QStringList songIds(int count)
    {
        QStringList ids;
        for (int i = 0; i < count; ++i) {
            ids.append(QStringLiteral("s0-0-%1").arg(i));
        }
        return ids;
    }

    Testing::FakeNavidrome server;
    QTemporaryDir dir;
    QNetworkAccessManager network;
    HttpTransport transport;
    LibraryService library;
    std::unique_ptr<SubsonicClient> client;
    LrclibClient lrclib{LrclibClient::Options{}};
    LyricsService lyrics{&lrclib};
    QObject probe;

private:
    bool m_started = false;
};
} // namespace Araeplay::OfflineTesting
