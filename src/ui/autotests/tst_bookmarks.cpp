// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_bookmarks.cpp to the Rust list model Bookmarks (crate flutterplay_desktop, module bookmarks). The
// core runs on the fake server, as in the application. The case names are the names of tst_bookmarks.cpp.
//
// DIFFERENCES FROM tst_bookmarks.cpp (see the report of the slice):
//  - The Rust objects change when the core answers, so the checks wait (QTRY) for the value. A deleted bookmark leaves the model at once
//    (the object follows the core notice), but the first checks after a disconnect wait for the state.
//  - The host of playBookmarkRespectsGroupControl is a device of the C++ group code (CppDevice): the Rust objects have one core in the process.
//    The core answers the refusal, so the case waits for the signal.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/bookmarks.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/autotests/groupdevice.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
} // namespace

class TestBookmarksRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Bookmarks> bookmarks;
    };

    /// Make the objects and wait until the backend is ready, its first sync has ended, and the bookmarks are loaded. The QTRY macros need
    /// a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.playback->linkOfflineMode(f.session->offlineModeOf());
        f.bookmarks = std::make_unique<Rust::Bookmarks>();
        f.bookmarks->linkOfflineMode(f.session->offlineModeOf());
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
        QTRY_VERIFY_WITH_TIMEOUT(f.bookmarks->property("loaded").toBool() && !f.bookmarks->property("loading").toBool(), waitMs);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C" (the peer device plays with mpv).
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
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
        Fixture f;
        makeFixture(server, f);
        Rust::Bookmarks &bookmarks = *f.bookmarks;
        QCOMPARE(bookmarks.property("count").toInt(), 1);
        const QHash<int, QByteArray> roles = bookmarks.roleNames();
        const QModelIndex row0 = bookmarks.index(0, 0);
        QCOMPARE(bookmarks.data(row0, roles.key("id")).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(bookmarks.data(row0, roles.key("positionMs")).toLongLong(), 42'000);
        QCOMPARE(bookmarks.data(row0, roles.key("comment")).toString(), QStringLiteral("Bridge"));
        QCOMPARE(bookmarks.item(0).value<Song>().id, QStringLiteral("s0-0-1"));
        QVERIFY(!bookmarks.item(1).isValid());
        // Server change is picked up on refresh().
        server.bookmarks.append({QStringLiteral("s1-0-0"),
                                 15'000,
                                 QStringLiteral("Chorus"),
                                 server.user,
                                 QStringLiteral("2026-11-19T09:00:00Z"),
                                 QStringLiteral("2026-11-19T09:00:00Z")});
        bookmarks.refresh();
        QTRY_COMPARE_WITH_TIMEOUT(bookmarks.property("count").toInt(), 2, waitMs);
        // Disconnect clears the model.
        f.session->signInAgain();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::NoServer, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(bookmarks.property("count").toInt(), 0, waitMs);
        QVERIFY(!bookmarks.property("loaded").toBool());
    }

    void createBookmarkCurrentAndDeleteWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Bookmarks &bookmarks = *f.bookmarks;
        QCOMPARE(bookmarks.property("count").toInt(), 0);
        QSignalSpy created(&bookmarks, &Rust::Bookmarks::bookmarkCreated);
        QSignalSpy deleted(&bookmarks, &Rust::Bookmarks::bookmarkDeleted);

        // Play a song, seek to 8 seconds, and bookmark the current song.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        // The scripted player does not advance by itself: the seek sets the position.
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        controllerOf(f).seek(8'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 7'500, waitMs);
        bookmarks.bookmarkCurrent(QStringLiteral("  Nice riff  "));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        QCOMPARE(created.constFirst().at(0).toString(), QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(bookmarks.property("count").toInt(), 1, waitMs);
        const QHash<int, QByteArray> roles = bookmarks.roleNames();
        QCOMPARE(bookmarks.data(bookmarks.index(0, 0), roles.key("comment")).toString(), QStringLiteral("Nice riff"));
        QVERIFY(bookmarks.data(bookmarks.index(0, 0), roles.key("positionMs")).toLongLong() >= 7'500);
        QTRY_COMPARE_WITH_TIMEOUT(server.bookmarks.size(), 1, waitMs);

        // Delete the bookmark.
        bookmarks.deleteBookmark(QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(bookmarks.property("count").toInt(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(server.bookmarks.isEmpty(), waitMs);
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
        Fixture f;
        makeFixture(server, f);
        Rust::Bookmarks &bookmarks = *f.bookmarks;
        QTRY_COMPARE_WITH_TIMEOUT(bookmarks.property("count").toInt(), 1, waitMs);

        // Play when the song is not current: replaces queue, plays, and seeks to 10s.
        bookmarks.playBookmark(0);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("currentSong").value<Song>().id, QStringLiteral("s0-0-2"), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 9'500, waitMs);
        // Seek back to 1s and pause, then playBookmark(0) while the song is already current.
        controllerOf(f).seek(1'000);
        controllerOf(f).pause();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() < 3'000, waitMs);
        bookmarks.playBookmark(0);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 9'500, waitMs);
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
        Fixture f;
        makeFixture(server, f);
        Rust::Bookmarks &bookmarks = *f.bookmarks;
        QTRY_COMPARE_WITH_TIMEOUT(bookmarks.property("count").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!bookmarks.property("loading").toBool(), waitMs);
        QVERIFY(f.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(f.session->offlineModeOf()->getOffline(), 10'000);
        server.clearHits();
        QSignalSpy errors(&bookmarks, &Rust::Bookmarks::errorOccurred);
        bookmarks.createBookmark(QStringLiteral("s0-0-1"), 3'000, QStringLiteral("Offline"));
        QCOMPARE(errors.size(), 1);
        QCOMPARE(errors.constFirst().at(0).toString(), QStringLiteral("Not available in offline mode"));
        bookmarks.deleteBookmark(QStringLiteral("s0-0-0"));
        QCOMPARE(errors.size(), 2);
        bookmarks.refresh();
        QTest::qWait(50);
        QCOMPARE(server.hits(QStringLiteral("/rest/createBookmark")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/deleteBookmark")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getBookmarks")), 0);
        QCOMPARE(bookmarks.property("count").toInt(), 1);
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
        serveAudio(server);
        QVERIFY(server.start());

        // The host is a device of the C++ group code, in the mode "host controls" (the Rust device is the guest, as the C++ test says).
        MemoryCredentialStore hostCredentials;
        CppDevice host(server, hostCredentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Host Group"), QStringLiteral("Host"), Flutterplay::GroupMode::HostControl, 0));
        QTRY_VERIFY_WITH_TIMEOUT(host.group()->inGroup(), waitMs);

        // The guest joins the group of the host.
        Fixture guest;
        makeFixture(server, guest);
        QTRY_COMPARE_WITH_TIMEOUT(guest.bookmarks->property("count").toInt(), 1, waitMs);
        guest.playback->getGroup()->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Guest"));
        QTRY_VERIFY_WITH_TIMEOUT(guest.playback->getGroup()->inGroupValue(), waitMs);
        QVERIFY(!guest.playback->getGroup()->canControlValue());

        QSignalSpy errors(guest.bookmarks.get(), &Rust::Bookmarks::errorOccurred);
        guest.bookmarks->playBookmark(0);
        // The core answers, so the check waits (the C++ test checks at once).
        QTRY_COMPARE_WITH_TIMEOUT(errors.size(), 1, waitMs);
        QCOMPARE(guest.playback->getQueue()->property("count").toInt(), 0);
    }

    /// The Rust list model has the contract of the C++ class (Bookmarks.json: the properties, the methods, the signals, and the roles).
    void theContractOfBookmarksStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Bookmarks.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Bookmarks.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        // The roles of the rows are checked by tst_qmlcontract (a model has its roles in the contract of the rows).
        golden.remove(QStringLiteral("roles"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Bookmarks::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_MAIN(TestBookmarksRs)
#include "tst_bookmarks.moc"
