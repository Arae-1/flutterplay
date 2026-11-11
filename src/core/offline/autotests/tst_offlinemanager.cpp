// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server and temporary folders only. No test talks to a real server.
#include "core/offline/offlinemanager.h"
#include "offlinefixture.h"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::OfflineTesting;
using Araeplay::Testing::FakeNavidrome;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;

QByteArray contentOf(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

/// The offline files (no part files) under a folder.
QStringList filesUnder(const QString &directory)
{
    QStringList files;
    QDirIterator iterator(directory, QDir::Files, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        files.append(iterator.next());
    }
    return files;
}

QStringList mediaFilesUnder(const QString &root)
{
    QStringList files;
    for (const QString &file : filesUnder(root)) {
        if (file.contains(QLatin1String("/media/"))) {
            files.append(file);
        }
    }
    return files;
}
} // namespace

class TestOfflineManager : public QObject
{
    Q_OBJECT

private:
    /// A manager for a fake server with 2 albums of 4 songs: al0-0 has s0-0-0 to s0-0-3, and al0-1 has s0-1-0 to s0-1-3.
    struct Setup {
        explicit Setup(bool chosen = true, int songs = 4, int albums = 2)
            : f(songs, albums)
            , manager(&f.transport)
        {
            manager.setServer(&f.library, f.client.get(), &f.lyrics, Fixture::profileId());
            manager.setSettings(OfflineSettings::fromStored(f.root(), QStringLiteral("original"), chosen), f.dir.path());
            manager.downloader()->setFreeSpaceFunction([](const QString &) {
                return kPlentyOfSpace;
            });
            manager.downloader()->setRetryDelays({0, 0, 0});
            manager.start();
        }

        bool pin(PinKind kind, const QString &id, PinError *error = nullptr)
        {
            QSignalSpy spy(&manager, &OfflineManager::pinFinished);
            manager.pin(kind, id);
            if (!waitFor([&spy]() {
                    return !spy.isEmpty();
                })) {
                return false;
            }
            if (error) {
                *error = spy.first().at(2).value<PinError>();
            }
            return spy.first().at(2).value<PinError>() == PinError::None;
        }

        bool waitIdle()
        {
            return waitFor([this]() {
                return manager.downloader()->isIdle();
            });
        }

        OfflineSyncReport sync()
        {
            QSignalSpy spy(&manager, &OfflineManager::syncFinished);
            manager.sync();
            if (!waitFor([&spy]() {
                    return !spy.isEmpty();
                })) {
                return {};
            }
            if (manager.isAllowed()) {
                waitIdle();
            }
            return spy.first().first().value<OfflineSyncReport>();
        }

        bool unpin(PinKind kind, const QString &id)
        {
            QSignalSpy spy(&manager, &OfflineManager::unpinFinished);
            manager.unpin(kind, id);
            return waitFor([&spy]() {
                       return !spy.isEmpty();
                   })
                && waitIdle();
        }

        QStringList playable()
        {
            return f.offline<QStringList>([](OfflineStore &store) {
                return store.playableSongIds();
            });
        }

        QStringList members(PinKind kind, const QString &id)
        {
            return f.offline<QStringList>([=](OfflineStore &store) {
                return store.memberSongIds(kind, id);
            });
        }

        QString absolute(const QString &relative) const
        {
            return OfflineStorage(manager.storageRoot(), Fixture::profileId()).absolutePath(relative);
        }

        Fixture f;
        OfflineManager manager;
    };

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<OfflineSyncReport>();
        qRegisterMetaType<OfflineSettings>();
    }

    void pinningAnAlbumStoresTheRowsTheFilesTheCoversAndTheLyrics()
    {
        Setup s;
        QVERIFY(s.f.started());
        s.f.server.lyrics.insert(QStringLiteral("s0-0-2"), {false, 0, {{0, QStringLiteral("la la")}}});
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());

        QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")), Fixture::songIds(4));
        QCOMPARE(s.playable(), Fixture::songIds(4));
        for (const QString &id : Fixture::songIds(4)) {
            const OfflineFile file = *s.f.file(id);
            QCOMPARE(file.state, FileState::Ready);
            QCOMPARE(contentOf(s.absolute(file.path)), s.f.server.fileOf(id));
        }

        // The rows that the offline view needs: songs, album, artist.
        const auto counts = s.f.read<QList<int>>([](LibraryStore &store) {
            LibraryQuery songs;
            songs.entity = LibraryEntity::Song;
            LibraryQuery albums;
            albums.entity = LibraryEntity::Album;
            LibraryQuery artists;
            artists.entity = LibraryEntity::Artist;
            return QList<int>{store.count(songs), store.count(albums), store.count(artists)};
        });
        QCOMPARE(counts, (QList<int>{4, 1, 1}));
        const Song song = s.f.read<QList<Song>>([](LibraryStore &store) {
                               return store.songsByIds({QStringLiteral("s0-0-1")});
                           }).first();
        QCOMPARE(song.albumId, QStringLiteral("al0-0"));
        QCOMPARE(song.title, QStringLiteral("Song 0000-0-01"));
        QCOMPARE(song.updatedAt, QString()); // The OpenSubsonic answer has no update time.
        // All songs of an album have the cover of the album.
        QCOMPARE(song.coverArtId, QStringLiteral("al-al0-0"));
        QVERIFY(QFileInfo::exists(s.absolute(OfflineStorage::relativeCoverPath(QStringLiteral("al-al0-0")))));

        const auto lyrics = s.f.offline<std::optional<OfflineLyrics>>([](OfflineStore &store) {
            return store.lyrics(QStringLiteral("s0-0-2"));
        });
        QVERIFY(lyrics && lyrics->found);
        QVERIFY(s.f.offline<QStringList>([](OfflineStore &store) {
                        return store.songsWithoutLyrics();
                    })
                    .isEmpty());

        // The summary of the pin.
        std::optional<OfflinePin> summary;
        s.manager.pinById(PinKind::Album, QStringLiteral("al0-0"), &s.f.probe, [&summary](std::optional<OfflinePin> pin) {
            summary = pin;
        });
        QVERIFY(waitFor([&summary]() {
            return summary.has_value();
        }));
        QCOMPARE(summary->name, QStringLiteral("Album 0000-0"));
        QCOMPARE(summary->songCount, 4);
        QCOMPARE(summary->playableCount, 4);
        QCOMPARE(summary->pendingCount, 0);
    }

    void pinningAPlaylistAndASongStoresTheirRows()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1")));
        QVERIFY(s.pin(PinKind::Song, QStringLiteral("s0-1-3")));
        QVERIFY(s.waitIdle());
        QCOMPARE(s.members(PinKind::Playlist, QStringLiteral("p1")), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        QCOMPARE(s.members(PinKind::Song, QStringLiteral("s0-1-3")), (QStringList{QStringLiteral("s0-1-3")}));
        QCOMPARE(s.playable().size(), 3);

        const auto playlistSongs = s.f.read<QStringList>([](LibraryStore &store) {
            return store.playlistSongIds(QStringLiteral("p1"));
        });
        QCOMPARE(playlistSongs, (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        const auto playlist = s.f.read<std::optional<Playlist>>([](LibraryStore &store) {
            return store.playlistById(QStringLiteral("p1"));
        });
        QVERIFY(playlist);
        QCOMPARE(playlist->name, QStringLiteral("Favourites mix"));
    }

    void pinningSomethingThatTheServerDoesNotHaveFails()
    {
        Setup s;
        PinError error = PinError::None;
        QVERIFY(!s.pin(PinKind::Album, QStringLiteral("nope"), &error));
        QCOMPARE(error, PinError::NotFound);
        QVERIFY(s.members(PinKind::Album, QStringLiteral("nope")).isEmpty());
        s.f.server.http().stop();
        QVERIFY(!s.pin(PinKind::Album, QStringLiteral("al0-0"), &error));
        QCOMPARE(error, PinError::Unreachable);
        QVERIFY(s.f.offline<QList<OfflinePin>>([](OfflineStore &store) {
                        return store.pins();
                    })
                    .isEmpty());
    }

    void withoutAServerPinsGiveCodesAndNothingCrashes()
    {
        Setup s;
        s.manager.setServer(nullptr, nullptr, nullptr, QString());
        PinError error = PinError::None;
        QVERIFY(!s.pin(PinKind::Album, QStringLiteral("al0-0"), &error));
        QCOMPARE(error, PinError::NoServer);

        // These calls need the library. Each one returns at once without it.
        s.manager.unpin(PinKind::Album, QStringLiteral("al0-0"));
        s.manager.redownloadAll();
        bool pinsAnswered = false;
        s.manager.pins(this, [&](QList<OfflinePin> pins) {
            pinsAnswered = pins.isEmpty();
        });
        QVERIFY(pinsAnswered);
        bool byIdAnswered = false;
        s.manager.pinById(PinKind::Album, QStringLiteral("al0-0"), this, [&](std::optional<OfflinePin> pin) {
            byIdAnswered = !pin.has_value();
        });
        QVERIFY(byIdAnswered);
    }

    void twoPinsShareASongAndUnpinningOneKeepsIt()
    {
        for (const bool albumFirst : {true, false}) {
            Setup s;
            QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
            QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1"))); // s0-0-1 and s0-0-0 are in both pins.
            QVERIFY(s.waitIdle());
            QCOMPARE(s.playable(), Fixture::songIds(4));
            QCOMPARE(s.f.server.streamCalls.size(), 4); // One download for a song in two pins.

            const QString firstKind = albumFirst ? QStringLiteral("album") : QStringLiteral("playlist");
            if (albumFirst) {
                QVERIFY(s.unpin(PinKind::Album, QStringLiteral("al0-0")));
                // The songs of the playlist stay. The two other songs go.
                QCOMPARE(s.playable(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}));
                QCOMPARE(mediaFilesUnder(s.f.root()).size(), 2);
            } else {
                QVERIFY(s.unpin(PinKind::Playlist, QStringLiteral("p1")));
                QCOMPARE(s.playable(), Fixture::songIds(4));
                QCOMPARE(mediaFilesUnder(s.f.root()).size(), 4);
            }
            QVERIFY2(true, qPrintable(firstKind));

            if (albumFirst) {
                QVERIFY(s.unpin(PinKind::Playlist, QStringLiteral("p1")));
            } else {
                QVERIFY(s.unpin(PinKind::Album, QStringLiteral("al0-0")));
            }
            QVERIFY(s.playable().isEmpty());
            QVERIFY(mediaFilesUnder(s.f.root()).isEmpty());
            // The covers go too, and the records and the lyrics.
            QVERIFY(filesUnder(s.f.root()).isEmpty());
            QVERIFY(s.f.offline<QStringList>([](OfflineStore &store) {
                            return store.neededSongIds();
                        })
                        .isEmpty());
            QVERIFY(!s.f.file(QStringLiteral("s0-0-0")));
            QVERIFY(!s.f.offline<std::optional<OfflineLyrics>>([](OfflineStore &store) {
                         return store.lyrics(QStringLiteral("s0-0-0"));
                     }).has_value());
        }
    }

    void aSongThatTheUserPinnedAloneStaysWhenTheAlbumIsUnpinned()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.pin(PinKind::Song, QStringLiteral("s0-0-2")));
        QVERIFY(s.waitIdle());
        QVERIFY(s.unpin(PinKind::Album, QStringLiteral("al0-0")));
        QCOMPARE(s.playable(), (QStringList{QStringLiteral("s0-0-2")}));
        QCOMPARE(mediaFilesUnder(s.f.root()).size(), 1);
    }

    void aSyncAddsNewSongsAndDownloadsThem()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        s.f.server.setAlbumSongCount(0, 0, 6);
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.outcome, OfflineSyncReport::Outcome::Done);
        QCOMPARE(report.pinsChecked, 1);
        QCOMPARE(report.songsAdded, 2);
        QCOMPARE(report.songsRemoved + report.songsChanged + report.songsMissing + report.pinsFailed, 0);
        QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")), Fixture::songIds(6));
        QCOMPARE(s.playable(), Fixture::songIds(6));
    }

    void aSongThatTheServerChangedIsDownloadedAgainAndStaysPlayableUntilThen()
    {
        for (const bool changeOfSize : {true, false}) {
            Setup s;
            s.f.server.latencyMs = 150;
            QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
            QVERIFY(s.waitIdle());
            const QString id = QStringLiteral("s0-0-2");
            const OfflineFile before = *s.f.file(id);
            const QByteArray newContent(4000, 'z');
            s.f.server.songFiles.insert(id, newContent);
            if (changeOfSize) {
                s.f.server.songSizes.insert(id, 12345);
            } else {
                // Only the update time differs. The library cache gets it from the sync of the library: the cache has the new time here.
                const QString newTime = QStringLiteral("2026-12-01T00:00:00Z");
                s.f.server.songUpdatedAt.insert(id, newTime);
                QVERIFY(s.f.read<bool>([&](LibraryStore &store) {
                    Song song = store.songsByIds({id}).first();
                    song.updatedAt = newTime;
                    return store.upsertSongs({song}, 1);
                }));
                // The record has no update time yet, because the pin came from OpenSubsonic. So the time cannot tell a change.
                // The first sync stores nothing new. A later download records the time. The test sets the time of the record.
                QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
                    FinishedFile finished;
                    finished.songId = id;
                    finished.path = before.path;
                    finished.size = before.size;
                    finished.suffix = before.suffix;
                    finished.contentType = before.contentType;
                    finished.quality = before.quality;
                    finished.server = {before.server.size, before.server.suffix, QStringLiteral("2026-10-01T08:00:00Z")};
                    return store.recordFinished(finished);
                }));
            }
            QSignalSpy finished(&s.manager, &OfflineManager::syncFinished);
            s.manager.sync();
            QVERIFY(waitFor([&]() {
                return !finished.isEmpty();
            }));
            const OfflineSyncReport report = finished.first().first().value<OfflineSyncReport>();
            QCOMPARE(report.songsChanged, 1);
            // Right after the sync: marked as changed, queued, and the old file is there and playable.
            const OfflineFile marked = *s.f.file(id);
            QCOMPARE(marked.remote, RemoteState::Changed);
            QVERIFY(marked.hasFile());
            QVERIFY(QFileInfo::exists(s.absolute(marked.path)));
            QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
                return store.playableFile(id).has_value();
            }));

            QVERIFY(s.waitIdle());
            const OfflineFile after = *s.f.file(id);
            QCOMPARE(after.remote, RemoteState::Current);
            QCOMPARE(after.state, FileState::Ready);
            QCOMPARE(contentOf(s.absolute(after.path)), newContent);
            QCOMPARE(after.server.size, changeOfSize ? qint64(12345) : qint64(30'000'000));
            // The other songs did not change.
            QCOMPARE(s.f.file(QStringLiteral("s0-0-1"))->remote, RemoteState::Current);
            QCOMPARE(s.f.server.streamCalls.size(), 5);
        }
    }

    void aSongThatTheServerDeletedStaysAsMissingAndComesBack()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        const QString id = QStringLiteral("s0-0-1");
        const QString path = s.absolute(s.f.file(id)->path);

        s.f.server.removedSongs.insert(id);
        OfflineSyncReport report = s.sync();
        QCOMPARE(report.songsMissing, 1);
        QCOMPARE(report.pinsFailed, 0);
        OfflineFile file = *s.f.file(id);
        QCOMPARE(file.remote, RemoteState::Missing);
        QCOMPARE(file.state, FileState::Ready);
        QVERIFY(QFileInfo::exists(path));
        QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")).size(), 4); // The pin keeps the song.
        QVERIFY(s.playable().contains(id));
        // A second sync does not count it again, and nothing is downloaded.
        const int calls = s.f.server.streamCalls.size();
        report = s.sync();
        QCOMPARE(report.songsMissing, 0);
        QCOMPARE(s.f.server.streamCalls.size(), calls);

        // The song is back.
        s.f.server.removedSongs.remove(id);
        report = s.sync();
        QCOMPARE(s.f.file(id)->remote, RemoteState::Current);
        QCOMPARE(report.songsChanged, 0);
        QCOMPARE(s.f.server.streamCalls.size(), calls);

        // The user unpins the album: the song goes then.
        s.f.server.removedSongs.insert(id);
        s.sync();
        QCOMPARE(s.f.file(id)->remote, RemoteState::Missing);
        QVERIFY(s.unpin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(!QFileInfo::exists(path));
        QVERIFY(!s.f.file(id));
    }

    void aSongThatLeavesAPlaylistGoesWhenNoPinNeedsItAndTheOtherSongsStay()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1"))); // s0-0-1, s0-0-0
        QVERIFY(s.pin(PinKind::Song, QStringLiteral("s0-0-0")));
        QVERIFY(s.waitIdle());
        const QString leaving = QStringLiteral("s0-0-1");
        const QString leavingPath = s.absolute(s.f.file(leaving)->path);

        // The user removed s0-0-1 and s0-0-0 from the playlist on the server, and put s0-1-0 in. The songs are still on the server.
        s.f.server.addPlaylist(QStringLiteral("p1"), QStringLiteral("Favourites mix"), s.f.server.user, false, {QStringLiteral("s0-1-0")});
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.songsAdded, 1);
        QCOMPARE(report.songsRemoved, 2);
        QCOMPARE(report.songsMissing, 0);
        QCOMPARE(s.members(PinKind::Playlist, QStringLiteral("p1")), (QStringList{QStringLiteral("s0-1-0")}));
        QVERIFY(!QFileInfo::exists(leavingPath));
        QVERIFY(!s.f.file(leaving));
        // The song that the user pinned alone stays.
        QCOMPARE(s.f.file(QStringLiteral("s0-0-0"))->state, FileState::Ready);
        QCOMPARE(s.playable(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-1-0")}));
    }

    void aPlaylistThatTheServerDeletedKeepsItsPinAndItsSongs()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1")));
        QVERIFY(s.waitIdle());
        s.f.server.removePlaylist(QStringLiteral("p1"));
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.outcome, OfflineSyncReport::Outcome::Done);
        QCOMPARE(report.pinsFailed, 0);
        QCOMPARE(report.songsRemoved + report.songsMissing + report.songsChanged, 0);
        QCOMPARE(s.members(PinKind::Playlist, QStringLiteral("p1")).size(), 2);
        QCOMPARE(s.playable().size(), 2);
        for (const QString &id : s.playable()) {
            QCOMPARE(s.f.file(id)->remote, RemoteState::Current);
        }
    }

    void anAlbumThatTheServerDeletedMakesItsSongsMissing()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-1")));
        QVERIFY(s.pin(PinKind::Song, QStringLiteral("s0-0-3")));
        QVERIFY(s.waitIdle());
        // The fake server has no way to delete an album. A song pin of a song that the server removed shows the same rule.
        s.f.server.removedSongs.insert(QStringLiteral("s0-0-3"));
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.songsMissing, 1);
        QCOMPARE(s.f.file(QStringLiteral("s0-0-3"))->remote, RemoteState::Missing);
        QCOMPARE(s.f.file(QStringLiteral("s0-0-3"))->state, FileState::Ready);
        QCOMPARE(s.playable().size(), 5);
    }

    void anUnreachableServerLeavesEverythingAsItIs()
    {
        for (const bool stopped : {true, false}) {
            Setup s;
            QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
            QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1")));
            QVERIFY(s.waitIdle());
            const QStringList before = s.playable();
            // The server changed, but the client cannot see it.
            s.f.server.setAlbumSongCount(0, 0, 2);
            s.f.server.removedSongs.insert(QStringLiteral("s0-0-3"));
            if (stopped) {
                s.f.server.http().stop();
            } else {
                s.f.server.offline = true;
            }
            const OfflineSyncReport report = s.sync();
            QCOMPARE(report.outcome, OfflineSyncReport::Outcome::Unreachable);
            QVERIFY(!report.error.isEmpty());
            QCOMPARE(report.pinsFailed, 0);
            QCOMPARE(report.songsRemoved + report.songsAdded + report.songsMissing + report.songsChanged, 0);
            QVERIFY(!s.manager.isSyncing());
            QCOMPARE(s.playable(), before);
            QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")), Fixture::songIds(4));
            for (const QString &id : before) {
                QCOMPARE(s.f.file(id)->remote, RemoteState::Current);
                QCOMPARE(s.f.file(id)->state, FileState::Ready);
            }
            QCOMPARE(mediaFilesUnder(s.f.root()).size(), 4);
        }
    }

    void theFailureOfOnePinDoesNotStopTheOthers()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1")));
        QVERIFY(s.waitIdle());
        s.f.server.failingEndpoint = QStringLiteral("getAlbum"); // An API error for the album only.
        s.f.server.addPlaylist(QStringLiteral("p1"), QStringLiteral("Favourites mix"), s.f.server.user, false, {QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0"), QStringLiteral("s0-1-1")});
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.outcome, OfflineSyncReport::Outcome::Done);
        QCOMPARE(report.pinsChecked, 2);
        QCOMPARE(report.pinsFailed, 1);
        QVERIFY(!report.error.isEmpty());
        QCOMPARE(report.songsAdded, 1);
        QVERIFY(s.playable().contains(QStringLiteral("s0-1-1")));
        QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")), Fixture::songIds(4));
    }

    void noSyncAndNoDownloadRunInOfflineMode()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        s.manager.setAllowed(false);
        QVERIFY(!s.manager.isAllowed());
        const int hits = s.f.server.hits(QStringLiteral("/rest/getAlbum"));
        const OfflineSyncReport report = s.sync();
        QCOMPARE(report.outcome, OfflineSyncReport::Outcome::NotAllowed);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getAlbum")), hits);
        QVERIFY(!s.manager.isSyncing());
        // The offline files stay playable.
        QCOMPARE(s.playable(), Fixture::songIds(4));
        s.manager.setAllowed(true);
        QCOMPARE(s.sync().outcome, OfflineSyncReport::Outcome::Done);
    }

    void withoutAFolderThePinIsStoredAndNothingIsDownloaded()
    {
        Setup s(false);
        QSignalSpy asked(&s.manager, &OfflineManager::storageNotChosen);
        QVERIFY(!s.manager.storageChosen());
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QCOMPARE(asked.size(), 1);
        QTest::qWait(300);
        QCOMPARE(s.f.server.streamCalls.size(), 0);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getCoverArt")), 0);
        QCOMPARE(s.manager.downloader()->stopReason(), OfflineDownloader::StopReason::NoStorage);
        QVERIFY(s.playable().isEmpty());
        QCOMPARE(s.members(PinKind::Album, QStringLiteral("al0-0")).size(), 4);
        QVERIFY(filesUnder(s.f.root()).isEmpty());

        // The user chooses the folder.
        s.manager.setSettings(OfflineSettings::fromStored(s.f.root(), QStringLiteral("original"), true), s.f.dir.path());
        QVERIFY(s.waitIdle());
        QCOMPARE(s.playable().size(), 4);
    }

    void changingTheFolderMovesTheFilesAndKeepsThemPlayable()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        const QString oldRoot = s.f.root();
        const QString newRoot = s.f.dir.filePath(QStringLiteral("moved"));
        const OfflineFile before = *s.f.file(QStringLiteral("s0-0-2"));

        QSignalSpy settingsSpy(&s.manager, &OfflineManager::settingsChanged);
        QSignalSpy progressSpy(&s.manager, &OfflineManager::storageMoveProgress);
        QSignalSpy finished(&s.manager, &OfflineManager::storageMoveFinished);
        s.manager.changeStorageDirectory(newRoot);
        QVERIFY(s.manager.isMovingStorage());
        QVERIFY(waitFor([&]() {
            return !finished.isEmpty();
        }));
        QVERIFY(finished.first().at(0).toBool());
        QCOMPARE(finished.first().at(2).value<StorageMoveError>(), StorageMoveError::None);
        QVERIFY(!s.manager.isMovingStorage());
        QCOMPARE(settingsSpy.size(), 1);
        QCOMPARE(settingsSpy.first().first().value<OfflineSettings>().storageDirectory, newRoot);
        QVERIFY(progressSpy.size() >= 1);
        QCOMPARE(s.manager.storageRoot(), newRoot);

        // The record is the same. The file is in the new folder. The old folder has no offline file.
        QCOMPARE(s.f.file(QStringLiteral("s0-0-2"))->path, before.path);
        QCOMPARE(contentOf(s.absolute(before.path)), s.f.server.fileOf(QStringLiteral("s0-0-2")));
        QVERIFY(s.absolute(before.path).startsWith(newRoot));
        QVERIFY(filesUnder(oldRoot).isEmpty());
        QCOMPARE(s.playable(), Fixture::songIds(4));

        // New downloads go to the new folder.
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-1")));
        QVERIFY(s.waitIdle());
        QCOMPARE(mediaFilesUnder(newRoot).size(), 8);
        QVERIFY(filesUnder(oldRoot).isEmpty());
    }

    void aFolderThatCannotBeUsedLeavesTheOldFolderInUse()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        const OfflineFile before = *s.f.file(QStringLiteral("s0-0-0"));

        const QString aFile = s.f.dir.filePath(QStringLiteral("a-file"));
        QFile file(aFile);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.close();
        const QList<std::pair<QString, StorageMoveError>> bad = {
            {QString(), StorageMoveError::NotAbsolute},
            {QStringLiteral("relative/path"), StorageMoveError::NotAbsolute},
            {aFile, StorageMoveError::NotUsable},
            {s.f.root(), StorageMoveError::SameFolder},
            {s.f.root() + QStringLiteral("/inside"), StorageMoveError::Nested},
            {s.f.dir.path(), StorageMoveError::Nested},
        };
        for (const auto &[directory, expected] : bad) {
            QSignalSpy finished(&s.manager, &OfflineManager::storageMoveFinished);
            s.manager.changeStorageDirectory(directory);
            QVERIFY2(waitFor([&]() {
                return !finished.isEmpty();
            }),
                     qPrintable(directory));
            QVERIFY2(!finished.first().at(0).toBool(), qPrintable(directory));
            QVERIFY2(finished.first().at(2).value<StorageMoveError>() == expected, qPrintable(directory));
            QVERIFY(!s.manager.isMovingStorage());
            QCOMPARE(s.manager.storageRoot(), s.f.root());
        }
        QCOMPARE(contentOf(s.absolute(before.path)), s.f.server.fileOf(QStringLiteral("s0-0-0")));
        QCOMPARE(s.playable(), Fixture::songIds(4));
    }

    void aCancelledMoveLeavesTheFilesWhereTheyWere()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        const QString newRoot = s.f.dir.filePath(QStringLiteral("moved"));
        QSignalSpy settingsSpy(&s.manager, &OfflineManager::settingsChanged);
        QSignalSpy finished(&s.manager, &OfflineManager::storageMoveFinished);
        s.manager.changeStorageDirectory(newRoot);
        s.manager.cancelStorageMove();
        QVERIFY(waitFor([&]() {
            return !finished.isEmpty();
        }));
        // The cancel may come too late for a small copy. Both ends are complete and have no file in two places.
        const bool ok = finished.first().at(0).toBool();
        const bool cancelled = finished.first().at(1).toBool();
        if (ok) {
            QVERIFY(!cancelled);
            QCOMPARE(s.manager.storageRoot(), newRoot);
            QVERIFY(filesUnder(s.f.root()).isEmpty());
        } else {
            QVERIFY(cancelled);
            QCOMPARE(settingsSpy.size(), 0);
            QCOMPARE(s.manager.storageRoot(), s.f.root());
            QVERIFY(filesUnder(newRoot).isEmpty());
        }
        QCOMPARE(s.playable(), Fixture::songIds(4));
        for (const QString &id : s.playable()) {
            QVERIFY(QFileInfo::exists(s.absolute(s.f.file(id)->path)));
        }
        // The downloads work after the move.
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-1")));
        QVERIFY(s.waitIdle());
        QCOMPARE(s.playable().size(), 8);
    }

    void aNewQualityDownloadsAgainAndTheOldFilesStayPlayableUntilThen()
    {
        Setup s;
        s.f.server.latencyMs = 250;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        QVERIFY(s.f.file(QStringLiteral("s0-0-0"))->path.endsWith(QLatin1String(".flac")));
        const QString oldPath = s.absolute(s.f.file(QStringLiteral("s0-0-0"))->path);

        // A new setting changes only the next downloads.
        const OfflineSettings settings = OfflineSettings::fromStored(s.f.root(), QStringLiteral("mp3@64"), true);
        s.manager.setSettings(settings, s.f.dir.path());
        QVERIFY(s.waitIdle());
        QCOMPARE(s.f.file(QStringLiteral("s0-0-0"))->quality, QStringLiteral("original"));
        QCOMPARE(s.f.server.streamCalls.size(), 4);

        QSignalSpy queued(&s.manager, &OfflineManager::redownloadQueued);
        s.manager.redownloadAll();
        QVERIFY(waitFor([&]() {
            return !queued.isEmpty();
        }));
        QCOMPARE(queued.first().first().toInt(), 4);
        // The old files are there and playable. The downloads need time because of the latency of the server.
        QVERIFY(s.f.offline<bool>([](OfflineStore &store) {
            return store.playableFile(QStringLiteral("s0-0-0")).has_value();
        }));
        QVERIFY(QFileInfo::exists(oldPath));

        QVERIFY(s.waitIdle());
        for (const QString &id : Fixture::songIds(4)) {
            const OfflineFile file = *s.f.file(id);
            QCOMPARE(file.state, FileState::Ready);
            QCOMPARE(file.quality, QStringLiteral("mp3@64"));
            QVERIFY(file.path.endsWith(QLatin1String(".mp3")));
            QCOMPARE(contentOf(s.absolute(file.path)), FakeNavidrome::transcodeOf(s.f.server.fileOf(id), 64));
        }
        QVERIFY(!QFileInfo::exists(oldPath));
        QCOMPARE(mediaFilesUnder(s.f.root()).size(), 4);

        // The same quality again queues nothing.
        QSignalSpy again(&s.manager, &OfflineManager::redownloadQueued);
        s.manager.redownloadAll();
        QVERIFY(waitFor([&]() {
            return !again.isEmpty();
        }));
        QCOMPARE(again.first().first().toInt(), 0);
    }

    void aPinnedPlaylistGivesTheAlbumAndArtistRowsOfItsSongsAndTheyStayAfterAPrune()
    {
        Setup s;
        s.f.server.addPlaylist(QStringLiteral("p2"), QStringLiteral("Mix"), s.f.server.user, false, {QStringLiteral("s0-0-0"), QStringLiteral("s0-1-2")});
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p2")));
        QVERIFY(s.waitIdle());

        const auto rows = [&]() {
            return s.f.read<QStringList>([](LibraryStore &store) {
                QStringList ids;
                for (const QString &id : store.albumIds()) {
                    ids.append(QStringLiteral("album:") + id);
                }
                LibraryQuery artists;
                artists.entity = LibraryEntity::Artist;
                for (const QVariant &row : store.fetch(artists, 0, 100)) {
                    ids.append(QStringLiteral("artist:") + row.value<Artist>().id);
                }
                ids.sort();
                return ids;
            });
        };
        const QStringList expected = {QStringLiteral("album:al0-0"), QStringLiteral("album:al0-1"), QStringLiteral("artist:ar0")};
        // The rows come after the pin is stored.
        QVERIFY(waitFor([&]() {
            return rows() == expected;
        }));
        // Only the rows of the albums, not the other songs of these albums.
        QCOMPARE(s.f.read<int>([](LibraryStore &store) {
                     LibraryQuery songs;
                     songs.entity = LibraryEntity::Song;
                     return store.count(songs);
                 }),
                 2);

        // A row that no pin needs goes in the prune. The rows of the pinned songs stay.
        Album stray;
        stray.id = QStringLiteral("stray");
        stray.name = QStringLiteral("Stray");
        QVERIFY(s.f.read<bool>([stray](LibraryStore &store) {
            return store.upsertAlbums({stray}, 1);
        }));
        QVERIFY(s.f.read<bool>([](LibraryStore &store) {
            return store.prune(1'000'000);
        }));
        QCOMPARE(rows(), expected);
        QCOMPARE(s.f.read<int>([](LibraryStore &store) {
                     LibraryQuery songs;
                     songs.entity = LibraryEntity::Song;
                     return store.count(songs);
                 }),
                 2);
    }

    void aSongPinGivesItsAlbumRowAndASecondSyncAsksNoAgain()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Song, QStringLiteral("s0-1-3")));
        QVERIFY(s.waitIdle());
        QVERIFY(waitFor([&]() {
            return s.f.read<QStringList>([](LibraryStore &store) {
                       return store.albumIds();
                   }) == QStringList{QStringLiteral("al0-1")};
        }));
        s.f.server.clearHits();
        QVERIFY(s.sync().outcome == OfflineSyncReport::Outcome::Done);
        QTest::qWait(300);
        // The sync reads the pin (getSong) and finds the album row. It asks for no album.
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getAlbum")), 0);
    }

    void aDownloadThatRunsDuringAMoveStartsAgainInTheNewFolderWithoutAPartFile()
    {
        Setup s(true, 1, 1);
        const QString id = QStringLiteral("s0-0-0");
        qint64 now = 1'000'000;
        s.manager.downloader()->setClock([&now]() {
            return now;
        });
        s.manager.downloader()->setRetryDelays({60'000, 60'000, 60'000});
        // The server breaks the first transfer. The part file stays, and the file waits for its new try.
        s.f.server.streamCuts.insert(id, {3000, true});
        QVERIFY(s.pin(PinKind::Song, id));
        QVERIFY(waitFor([&]() {
            const auto progress = s.manager.downloader()->progressOf(id);
            return progress && progress->state == OfflineDownloader::TransferState::WaitingForRetry;
        }));
        const auto partFiles = [](const QString &root) {
            QStringList parts;
            for (const QString &file : filesUnder(root)) {
                if (file.endsWith(QLatin1String(".part"))) {
                    parts.append(file);
                }
            }
            return parts;
        };
        QCOMPARE(partFiles(s.f.root()).size(), 1);

        const QString newRoot = s.f.dir.filePath(QStringLiteral("moved"));
        QSignalSpy finished(&s.manager, &OfflineManager::storageMoveFinished);
        s.manager.changeStorageDirectory(newRoot);
        QVERIFY(waitFor([&]() {
            return !finished.isEmpty();
        }));
        QVERIFY(finished.first().at(0).toBool());
        // The move copied no part file, and the old folder is empty.
        QVERIFY(partFiles(newRoot).isEmpty());
        QVERIFY(filesUnder(s.f.root()).isEmpty());

        // The new try starts at 0 in the new folder.
        const int callsBefore = static_cast<int>(s.f.server.streamCalls.size());
        now += 60'000;
        s.manager.downloader()->processRetries();
        QVERIFY(s.waitIdle());
        QCOMPARE(s.f.file(id)->state, FileState::Ready);
        QCOMPARE(s.f.server.streamCalls.size(), callsBefore + 1);
        QVERIFY(s.f.server.streamCalls.last().range.isEmpty());
        QCOMPARE(contentOf(s.absolute(s.f.file(id)->path)), s.f.server.fileOf(id));
        QVERIFY(s.absolute(s.f.file(id)->path).startsWith(newRoot));
        QVERIFY(partFiles(newRoot).isEmpty());
    }

    void theIndexOfLocalFilesFollowsReadyRemovedMovedAndReplacedFiles()
    {
        Setup s;
        OfflineLocalFiles *index = s.manager.localFiles();
        const auto pathsMatch = [&](const QStringList &ids) {
            for (const QString &id : ids) {
                const auto file = s.f.file(id);
                if (!file || index->songPath(id) != s.absolute(file->path)) {
                    return false;
                }
            }
            return true;
        };
        QCOMPARE(index->count(), 0);

        // Ready.
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        QVERIFY(waitFor([&]() {
            return index->count() == 4 && pathsMatch(Fixture::songIds(4));
        }));
        const QString before = index->songPath(QStringLiteral("s0-0-0"));
        QVERIFY(QFileInfo::exists(before));

        // Moved.
        const QString newRoot = s.f.dir.filePath(QStringLiteral("folder with spaces and ä"));
        QSignalSpy finished(&s.manager, &OfflineManager::storageMoveFinished);
        s.manager.changeStorageDirectory(newRoot);
        QVERIFY(waitFor([&]() {
            return !finished.isEmpty();
        }));
        QVERIFY(finished.first().at(0).toBool());
        QVERIFY(index->songPath(QStringLiteral("s0-0-0")).startsWith(newRoot));
        QVERIFY(QFileInfo::exists(index->songPath(QStringLiteral("s0-0-0"))));
        QCOMPARE(index->count(), 4);

        // Replaced by a new quality: the path has another suffix.
        s.manager.setSettings(OfflineSettings::fromStored(newRoot, QStringLiteral("mp3@64"), true), s.f.dir.path());
        s.manager.redownloadAll();
        QVERIFY(waitFor([&]() {
            return s.manager.downloader()->isIdle() && index->songPath(QStringLiteral("s0-0-0")).endsWith(QLatin1String(".mp3"));
        }));
        QVERIFY(waitFor([&]() {
            return pathsMatch(Fixture::songIds(4));
        }));
        QVERIFY(QFileInfo::exists(index->songPath(QStringLiteral("s0-0-3"))));

        // Removed.
        QVERIFY(s.unpin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(waitFor([&]() {
            return index->count() == 0;
        }));
    }

    void aLostFileLeavesTheIndexAndTheDownloaderMakesItAgain()
    {
        Setup s;
        const QString id = QStringLiteral("s0-0-1");
        QVERIFY(s.pin(PinKind::Song, id));
        QVERIFY(s.waitIdle());
        OfflineLocalFiles *index = s.manager.localFiles();
        QVERIFY(waitFor([&]() {
            return index->hasSong(id);
        }));
        const QString path = index->songPath(id);
        QVERIFY(QFile::remove(path));

        s.manager.reportLostFile(id);
        QVERIFY(!index->hasSong(id));
        QVERIFY(waitFor([&]() {
            return s.f.file(id)->state == FileState::Ready && QFileInfo::exists(path);
        }));
        QVERIFY(s.waitIdle());
        QCOMPARE(contentOf(path), s.f.server.fileOf(id));
        QVERIFY(waitFor([&]() {
            return index->songPath(id) == path;
        }));
    }

    void aNewServerReplacesTheLibraryAndTheIndex()
    {
        Setup s;
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        OfflineLocalFiles *index = s.manager.localFiles();
        QVERIFY(waitFor([&]() {
            return index->count() == 4;
        }));

        // No server: nothing runs and no file is listed.
        s.manager.setServer(nullptr, nullptr, nullptr, QString());
        QCOMPARE(index->count(), 0);
        QCOMPARE(s.manager.downloader()->stopReason(), OfflineDownloader::StopReason::NoServer);

        // The server is back: the files of its library are listed again.
        s.manager.setServer(&s.f.library, s.f.client.get(), &s.f.lyrics, Fixture::profileId());
        QVERIFY(waitFor([&]() {
            return index->count() == 4;
        }));
        QVERIFY(waitFor([&]() {
            return s.manager.downloader()->isIdle();
        }));
        // A pin works after the switch.
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-1")));
        QVERIFY(s.waitIdle());
        QVERIFY(waitFor([&]() {
            return index->count() == 8;
        }));
    }

    void storedLyricsAnswerWithTheServerStopped()
    {
        Setup s;
        s.f.server.lyrics.insert(QStringLiteral("s0-0-2"), {true, 0, {{0, QStringLiteral("la la")}, {2000, QStringLiteral("li li")}}});
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-0")));
        QVERIFY(s.waitIdle());
        s.f.server.http().stop();
        s.f.server.clearHits();

        const auto fetch = [&](const QString &songId) {
            s.f.lyrics.cache().clear();
            LyricsResult result = LyricsResult::failed();
            bool done = false;
            s.f.lyrics.fetch({songId, QStringLiteral("Artist"), QStringLiteral("Title"), QStringLiteral("Album"), 200'000}, &s.f.probe, [&](LyricsResult answer) {
                result = std::move(answer);
                done = true;
            });
            waitFor([&]() {
                return done;
            });
            return result;
        };
        // The set of the songs with lyrics is read after the lyrics are stored. Wait until it has the song.
        LyricsResult found = fetch(QStringLiteral("s0-0-2"));
        QVERIFY(waitFor([&]() {
            found = fetch(QStringLiteral("s0-0-2"));
            return found.isFound();
        }));
        QVERIFY(found.lyrics.synced);
        QCOMPARE(found.lyrics.lines.size(), 2);
        QCOMPARE(found.lyrics.lines.at(1).text, QStringLiteral("li li"));
        QCOMPARE(found.lyrics.source, Lyrics::Source::Server);
        // A song that has the record "none" is not looked up. The answer is "not found", and not a failure.
        QCOMPARE(fetch(QStringLiteral("s0-0-0")).status, LyricsResult::Status::NotFound);
        // A song of no pin goes to the server, which does not answer.
        QCOMPARE(fetch(QStringLiteral("s0-1-0")).status, LyricsResult::Status::Failed);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);
    }

    void thePinsListAndTheSignalsFollowThePins()
    {
        Setup s;
        QSignalSpy changed(&s.manager, &OfflineManager::pinsChanged);
        QVERIFY(s.pin(PinKind::Album, QStringLiteral("al0-1")));
        QVERIFY(s.pin(PinKind::Playlist, QStringLiteral("p1")));
        QVERIFY(s.waitIdle());
        QVERIFY(changed.size() >= 2);
        QList<OfflinePin> pins;
        bool done = false;
        s.manager.pins(&s.f.probe, [&](QList<OfflinePin> list) {
            pins = list;
            done = true;
        });
        QVERIFY(waitFor([&done]() {
            return done;
        }));
        QCOMPARE(pins.size(), 2);
        QCOMPARE(pins.at(0).name, QStringLiteral("Album 0000-1")); // Sorted by name.
        QCOMPARE(pins.at(0).playableCount, 4);
        QCOMPARE(pins.at(1).kind, PinKind::Playlist);
        QCOMPARE(pins.at(1).songCount, 2);
    }
};

QTEST_MAIN(TestOfflineManager)
#include "tst_offlinemanager.moc"
