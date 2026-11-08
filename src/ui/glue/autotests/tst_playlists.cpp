// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "core/player/clicktrack.h"
#include "core/queue/queuecode.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/playback.h"
#include "ui/glue/playlists.h"
#include "ui/glue/queuesharing.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QClipboard>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestPlaylists : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;

    struct Fixture {
        Fixture(TestPlaylists *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , playlists(&session, &playback)
        {
            server.streamData = test->m_wav;
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
        }

        Session session;
        Playback playback;
        Playlists playlists;
    };

    static QStringList cachedPlaylistSongs(Session &session, const QString &playlistId)
    {
        QStringList ids;
        bool done = false;
        session.library()->run<QStringList>(
            [playlistId](LibraryStore &store) {
                return store.playlistSongIds(playlistId);
            },
            &session,
            [&ids, &done](QStringList result) {
                ids = std::move(result);
                done = true;
            });
        if (!QTest::qWaitFor([&done]() { return done; }, waitMs)) {
            qWarning("The library did not answer.");
        }
        return ids;
    }

    static Song makeSong(const QString &id)
    {
        Song s;
        s.id = id;
        s.title = QStringLiteral("Song ") + id;
        return s;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        const QString path = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 30));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void ownedAndSharedPlaylistsAreSplitCorrectly()
    {
        FakeNavidrome server(2, 1, 3);
        server.addPlaylist(QStringLiteral("shared1"), QStringLiteral("Bob's Mix"), QStringLiteral("bob"), true, {QStringLiteral("s0-0-0")});
        server.addPlaylist(QStringLiteral("shared2"), QStringLiteral("Carol's Mix"), QStringLiteral("carol"), true, {QStringLiteral("s0-0-1")});
        server.addPlaylist(QStringLiteral("noowner"), QStringLiteral("Local Mix"), QString(), false, {QStringLiteral("s0-0-2")});
        QVERIFY(server.start());
        Fixture f(this, server);

        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.ownedCount(), 3, waitMs);
        QCOMPARE(f.playlists.ownedPlaylists().size(), 3);
        QCOMPARE(f.playlists.sharedCount(), 2);
        QVERIFY(f.playlists.revision() > 0);

        QVERIFY(f.playlists.isOwned(QStringLiteral("p1")));
        QVERIFY(f.playlists.isOwned(QStringLiteral("p2")));
        QVERIFY(f.playlists.isOwned(QStringLiteral("noowner")));
        QVERIFY(!f.playlists.isOwned(QStringLiteral("shared1")));
        QVERIFY(!f.playlists.isOwned(QStringLiteral("shared2")));
        QVERIFY(!f.playlists.isOwned(QStringLiteral("missing")));

        const QVariant p1Var = f.playlists.playlist(QStringLiteral("p1"));
        QVERIFY(p1Var.isValid());
        QCOMPARE(p1Var.value<Playlist>().name, QStringLiteral("Favourites mix"));
        QVERIFY(f.playlists.playlist(QStringLiteral("shared1")).isValid());
        QVERIFY(!f.playlists.playlist(QStringLiteral("missing")).isValid());
    }

    void createPlaylistAndVariantsWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.ownedCount(), 2, waitMs);

        QSignalSpy created(&f.playlists, &Playlists::playlistCreated);
        QSignalSpy messages(&f.playlists, &Playlists::message);

        f.playlists.createPlaylist(QStringLiteral("  Road Trip  "), true, {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")});
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        const QString newId = created.constFirst().at(0).toString();
        const QString newName = created.constFirst().at(1).toString();
        QCOMPARE(newName, QStringLiteral("Road Trip"));
        QCOMPARE(messages.size(), 1);
        QVERIFY(messages.constFirst().at(0).toString().contains(QStringLiteral("Road Trip")));

        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.ownedCount(), 3, waitMs);
        const Playlist pl = f.playlists.playlist(newId).value<Playlist>();
        QCOMPARE(pl.name, QStringLiteral("Road Trip"));
        QCOMPARE(pl.owner, server.user);
        QVERIFY(pl.isPublic);
        QCOMPARE(pl.songCount, 2);
        QCOMPARE(cachedPlaylistSongs(f.session, newId), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")}));

        // Create playlist with one song.
        f.playlists.createPlaylistWithSong(QStringLiteral("Single Song"), false, QVariant::fromValue(makeSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 2, waitMs);
        const QString singleId = created.at(1).at(0).toString();
        QCOMPARE(cachedPlaylistSongs(f.session, singleId), (QStringList{QStringLiteral("s0-0-1")}));

        // Create playlist from a library list (album al0-0 has 3 songs).
        f.playlists.createPlaylistFromList(QStringLiteral("From Album"), false, {{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 3, waitMs);
        const QString albumPlId = created.at(2).at(0).toString();
        QCOMPARE(cachedPlaylistSongs(f.session, albumPlId).size(), 3);

        // Create playlist from the play queue.
        f.playback.queue()->replace({makeSong(QStringLiteral("s1-0-0")), makeSong(QStringLiteral("s1-0-1"))}, 0);
        f.playlists.createPlaylistFromQueue(QStringLiteral("From Queue"), false);
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 4, waitMs);
        const QString queuePlId = created.at(3).at(0).toString();
        QCOMPARE(cachedPlaylistSongs(f.session, queuePlId), (QStringList{QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")}));
    }

    void addRemoveMoveRenameSetPublicAndDeleteWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.ownedCount(), 2, waitMs);

        QSignalSpy messages(&f.playlists, &Playlists::message);
        QSignalSpy renamed(&f.playlists, &Playlists::playlistRenamed);
        QSignalSpy deleted(&f.playlists, &Playlists::playlistDeleted);

        // p2 starts empty. Add one song.
        f.playlists.addSong(QStringLiteral("p2"), QVariant::fromValue(makeSong(QStringLiteral("s0-0-0"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, waitMs);
        QCOMPARE(cachedPlaylistSongs(f.session, QStringLiteral("p2")), (QStringList{QStringLiteral("s0-0-0")}));

        // Add a list of songs from album al1-0 (s1-0-0, s1-0-1, s1-0-2).
        f.playlists.addList(QStringLiteral("p2"), {{QStringLiteral("albumId"), QStringLiteral("al1-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, waitMs);
        QCOMPARE(cachedPlaylistSongs(f.session, QStringLiteral("p2")),
                 (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-0-2")}));

        // Remove song at index 1 (s1-0-0).
        f.playlists.removeSongAt(QStringLiteral("p2"), 1);
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 3, waitMs);
        QCOMPARE(cachedPlaylistSongs(f.session, QStringLiteral("p2")),
                 (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-0-2")}));

        // Move song from index 2 (s1-0-2) to index 0.
        const int hitsBefore = server.hits(QStringLiteral("/rest/createPlaylist"));
        f.playlists.moveSong(QStringLiteral("p2"), 2, 0);
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/createPlaylist")), hitsBefore + 1, waitMs);
        QCOMPARE(cachedPlaylistSongs(f.session, QStringLiteral("p2")),
                 (QStringList{QStringLiteral("s1-0-2"), QStringLiteral("s0-0-0"), QStringLiteral("s1-0-1")}));

        // Rename p2.
        f.playlists.rename(QStringLiteral("p2"), QStringLiteral("  New Name  "));
        QTRY_COMPARE_WITH_TIMEOUT(renamed.size(), 1, waitMs);
        QCOMPARE(renamed.constFirst().at(0).toString(), QStringLiteral("p2"));
        QCOMPARE(renamed.constFirst().at(1).toString(), QStringLiteral("New Name"));
        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.playlist(QStringLiteral("p2")).value<Playlist>().name, QStringLiteral("New Name"), waitMs);

        // Set public state to false, then true.
        f.playlists.setPublic(QStringLiteral("p2"), false);
        QTRY_VERIFY_WITH_TIMEOUT(!f.playlists.playlist(QStringLiteral("p2")).value<Playlist>().isPublic, waitMs);
        f.playlists.setPublic(QStringLiteral("p2"), true);
        QTRY_VERIFY_WITH_TIMEOUT(f.playlists.playlist(QStringLiteral("p2")).value<Playlist>().isPublic, waitMs);

        // Delete p2.
        f.playlists.remove(QStringLiteral("p2"));
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), QStringLiteral("p2"));
        QTRY_VERIFY_WITH_TIMEOUT(!f.playlists.playlist(QStringLiteral("p2")).isValid(), waitMs);
        QCOMPARE(f.playlists.ownedCount(), 1);
    }

    void copyCodeSaveToFileAndQueueSharingImportWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.playlists.ownedCount(), 2, waitMs);

        QSignalSpy messages(&f.playlists, &Playlists::message);
        QSignalSpy errors(&f.playlists, &Playlists::errorOccurred);

        // p1 has songs s0-0-1, s0-0-0 and name "Favourites mix".
        QGuiApplication::clipboard()->clear();
        f.playlists.copyCode(QStringLiteral("p1"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, waitMs);
        QCOMPARE(messages.constFirst().at(0).toString(), QStringLiteral("Playlist code copied"));
        const QString code = QGuiApplication::clipboard()->text();
        QVERIFY(code.startsWith(QLatin1String("araeplay-playlist:1:")));

        // Save p1 to a file.
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QUrl fileUrl = QUrl::fromLocalFile(dir.filePath(QStringLiteral("fav.araeplay-playlist")));
        f.playlists.saveToFile(QStringLiteral("p1"), fileUrl);
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, waitMs);
        QCOMPARE(messages.at(1).at(0).toString(), QStringLiteral("Playlist saved"));

        QFile savedFile(fileUrl.toLocalFile());
        QVERIFY(savedFile.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(savedFile.readAll()).trimmed(), code);

        // Empty playlist p2 cannot be exported.
        f.playlists.copyCode(QStringLiteral("p2"));
        QTRY_COMPARE_WITH_TIMEOUT(errors.size(), 1, waitMs);
        QVERIFY(!errors.constFirst().at(0).toString().isEmpty());

        // Import the playlist code with QueueSharing.
        QueueSharing *sharing = f.playback.sharing();
        QVERIFY(sharing->load(code));
        QTRY_COMPARE_WITH_TIMEOUT(sharing->state(), QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing->importedName(), QStringLiteral("Favourites mix"));
        QCOMPARE(sharing->resolvedSongIds(), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));

        sharing->reset();
        QVERIFY(sharing->importedName().isEmpty());
        QVERIFY(sharing->resolvedSongIds().isEmpty());
    }
};

QTEST_MAIN(TestPlaylists)
#include "tst_playlists.moc"
