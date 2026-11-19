// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server and fake group discovery only. No test talks to a real server.
#include "core/player/clicktrack.h"
#include "group/groupplayback.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestBookmarks : public QObject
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
        Fixture(TestBookmarks *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , bookmarks(&session, &playback)
        {
            server.streamData = test->m_wav;
            playback.setGroupDiscovery(&publisher, &browserBackend);
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            QSignalSpy synced(&session, &Session::syncFinished);
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_COMPARE_WITH_TIMEOUT(synced.size(), 1, 30'000);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
            QTRY_VERIFY_WITH_TIMEOUT(bookmarks.isLoaded() && !bookmarks.isLoading(), waitMs);
        }

        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        Playback playback;
        Bookmarks bookmarks;
    };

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

    void loadsOnReadyClearsOnDisconnectAndReloadsOnRefresh()
    {
        FakeNavidrome server(2, 1, 3);
        server.bookmarks.append({QStringLiteral("s0-0-1"),
                                 42'000,
                                 QStringLiteral("Bridge"),
                                 server.user,
                                 QStringLiteral("2026-11-19T08:00:00Z"),
                                 QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(server.start());
        Fixture f(this, server);

        QTRY_VERIFY_WITH_TIMEOUT(f.bookmarks.isLoaded(), waitMs);
        QCOMPARE(f.bookmarks.count(), 1);
        const QHash<int, QByteArray> roles = f.bookmarks.roleNames();
        const QModelIndex row0 = f.bookmarks.index(0, 0);
        QCOMPARE(f.bookmarks.data(row0, roles.key("id")).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(f.bookmarks.data(row0, roles.key("positionMs")).toLongLong(), 42'000);
        QCOMPARE(f.bookmarks.data(row0, roles.key("comment")).toString(), QStringLiteral("Bridge"));
        QCOMPARE(f.bookmarks.item(0).value<Song>().id, QStringLiteral("s0-0-1"));
        QVERIFY(!f.bookmarks.item(1).isValid());

        // Server change is picked up on refresh().
        server.bookmarks.append({QStringLiteral("s1-0-0"),
                                 15'000,
                                 QStringLiteral("Chorus"),
                                 server.user,
                                 QStringLiteral("2026-11-19T09:00:00Z"),
                                 QStringLiteral("2026-11-19T09:00:00Z")});
        f.bookmarks.refresh();
        QTRY_COMPARE_WITH_TIMEOUT(f.bookmarks.count(), 2, waitMs);

        // Disconnect clears the model.
        f.session.signInAgain();
        QCOMPARE(f.session.state(), Session::NoServer);
        QCOMPARE(f.bookmarks.count(), 0);
        QVERIFY(!f.bookmarks.isLoaded());
    }

    void createBookmarkCurrentAndDeleteWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_VERIFY_WITH_TIMEOUT(f.bookmarks.isLoaded(), waitMs);
        QCOMPARE(f.bookmarks.count(), 0);

        QSignalSpy created(&f.bookmarks, &Bookmarks::bookmarkCreated);
        QSignalSpy deleted(&f.bookmarks, &Bookmarks::bookmarkDeleted);

        // Play a song, seek to 8 seconds, and bookmark the current song.
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        f.playback.controller()->seek(8'000);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() >= 7'500, waitMs);

        f.bookmarks.bookmarkCurrent(QStringLiteral("  Nice riff  "));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        QCOMPARE(created.constFirst().at(0).toString(), QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(f.bookmarks.count(), 1, waitMs);

        const QHash<int, QByteArray> roles = f.bookmarks.roleNames();
        QCOMPARE(f.bookmarks.data(f.bookmarks.index(0, 0), roles.key("comment")).toString(), QStringLiteral("Nice riff"));
        QVERIFY(f.bookmarks.data(f.bookmarks.index(0, 0), roles.key("positionMs")).toLongLong() >= 7'500);
        QCOMPARE(server.bookmarks.size(), 1);

        // Delete the bookmark.
        f.bookmarks.deleteBookmark(QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(f.bookmarks.count(), 0);
        QVERIFY(server.bookmarks.isEmpty());
    }

    void playBookmarkStartsAndSeeksOrSeeksCurrentSong()
    {
        FakeNavidrome server(2, 1, 3);
        server.bookmarks.append({QStringLiteral("s0-0-2"),
                                 10'000,
                                 QStringLiteral("Outro"),
                                 server.user,
                                 QStringLiteral("2026-11-19T08:00:00Z"),
                                 QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.bookmarks.count(), 1, waitMs);

        // Play when the song is not current: replaces queue, plays, and seeks to 10s.
        f.bookmarks.playBookmark(0);
        QTRY_COMPARE_WITH_TIMEOUT(f.playback.queue()->currentSong().id, QStringLiteral("s0-0-2"), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() >= 9'500, waitMs);

        // Seek back to 1s and pause, then playBookmark(0) while the song is already current.
        f.playback.controller()->seek(1'000);
        f.playback.controller()->pause();
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() < 3'000, waitMs);

        f.bookmarks.playBookmark(0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() >= 9'500, waitMs);
    }

    void offlineModeBlocksWritesAndRefresh()
    {
        FakeNavidrome server(2, 1, 3);
        server.bookmarks.append({QStringLiteral("s0-0-0"),
                                 5'000,
                                 QStringLiteral("Start"),
                                 server.user,
                                 QStringLiteral("2026-11-19T08:00:00Z"),
                                 QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.bookmarks.count(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.bookmarks.isLoading(), waitMs);

        QVERIFY(f.session.offlineMode()->setManualOffline(true));
        server.clearHits();

        QSignalSpy errors(&f.bookmarks, &Bookmarks::errorOccurred);
        f.bookmarks.createBookmark(QStringLiteral("s0-0-1"), 3'000, QStringLiteral("Offline"));
        QCOMPARE(errors.size(), 1);
        f.bookmarks.deleteBookmark(QStringLiteral("s0-0-0"));
        QCOMPARE(errors.size(), 2);
        f.bookmarks.refresh();
        QTest::qWait(50);

        QCOMPARE(server.hits(QStringLiteral("/rest/createBookmark")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/deleteBookmark")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getBookmarks")), 0);
        QCOMPARE(f.bookmarks.count(), 1);
    }

    void playBookmarkRespectsGroupControl()
    {
        FakeNavidrome server(2, 1, 3);
        server.bookmarks.append({QStringLiteral("s0-0-2"),
                                 10'000,
                                 QStringLiteral("Solo"),
                                 server.user,
                                 QStringLiteral("2026-11-19T08:00:00Z"),
                                 QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(server.start());

        // Host in HostControl mode.
        QTemporaryDir hostData;
        QTemporaryDir hostCache;
        MemoryCredentialStore hostCreds;
        FakePublisher hostPublisher;
        FakeBrowserBackend hostBrowser;
        Session hostSession(hostData.path(), hostCache.path(), &hostCreds);
        Playback hostPlayback(&hostSession);
        hostPlayback.setGroupDiscovery(&hostPublisher, &hostBrowser);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(hostPlayback.initialize(options));
        hostSession.start();
        hostSession.connectToServer(QString(), server.url().toString(), server.user, server.password);
        hostSession.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(hostSession.state(), Session::Ready, waitMs);
        QVERIFY(hostPlayback.group()->host(QStringLiteral("Host Group"), QStringLiteral("Host"), GroupMode::HostControl, 0));
        QTRY_VERIFY_WITH_TIMEOUT(hostPlayback.group()->inGroup(), waitMs);

        // Guest joins the HostControl group.
        Fixture guest(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(guest.bookmarks.count(), 1, waitMs);
        guest.playback.group()->join(QStringLiteral("127.0.0.1"), hostPlayback.group()->port(), hostPlayback.group()->joinKey(), QStringLiteral("Guest"));
        QTRY_VERIFY_WITH_TIMEOUT(guest.playback.group()->inGroup(), waitMs);
        QVERIFY(!guest.playback.group()->canControl());

        QSignalSpy errors(&guest.bookmarks, &Bookmarks::errorOccurred);
        guest.bookmarks.playBookmark(0);
        QCOMPARE(errors.size(), 1);
        QCOMPARE(guest.playback.queue()->count(), 0);
    }
};

QTEST_MAIN(TestBookmarks)
#include "tst_bookmarks.moc"
