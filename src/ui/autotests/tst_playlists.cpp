// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_playlists.cpp to the Rust object Playlists (crate flutterplay_desktop, module playlists). The core
// runs on the fake server, as in the application. The case names are the names of tst_playlists.cpp. The cache is read through the
// test hook library_playlist_songs (testing.rs).
//
// DIFFERENCES FROM tst_playlists.cpp (see the report of the slice):
//  - The Rust objects change when the core answers, so the checks wait (QTRY) for the value.
//  - The queue of the test is made with playSongList (the Rust Playback starts the songs). The C++ test replaced the queue only.
//  - copyCodeSaveToFileAndQueueSharingImportWork: the copy, the save, and the import with the QueueSharing child of the playback object.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playlists.cxxqt.h"
#include "flutterplay_desktop/src/queue_sharing.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QClipboard>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;

/// The ids of the songs of a playlist in the library cache, in order.
QStringList cachedPlaylistSongs(const QString &playlistId)
{
    const std::string key = playlistId.toStdString();
    const QString joined = QString::fromStdString(std::string(library_playlist_songs(::rust::Str(key))));
    return joined.isEmpty() ? QStringList() : joined.split(QLatin1Char('\n'));
}

Song makeSong(const QString &id)
{
    Song s;
    s.id = id;
    s.title = QStringLiteral("Song ") + id;
    return s;
}

QList<QVariant> songVariants(std::initializer_list<Song> songs)
{
    QList<QVariant> list;
    for (const Song &value : songs) {
        list.append(QVariant::fromValue(value));
    }
    return list;
}
} // namespace

class TestPlaylistsRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Playlists> playlists;
    };

    /// Make the objects and wait until the backend is ready and its first sync has ended. The QTRY macros need a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.playlists = std::make_unique<Rust::Playlists>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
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

    void ownedAndSharedPlaylistsAreSplitCorrectly()
    {
        FakeNavidrome server(2, 1, 3);
        server.addPlaylist(QStringLiteral("shared1"), QStringLiteral("Bob's Mix"), QStringLiteral("bob"), true, {QStringLiteral("s0-0-0")});
        server.addPlaylist(QStringLiteral("shared2"), QStringLiteral("Carol's Mix"), QStringLiteral("carol"), true, {QStringLiteral("s0-0-1")});
        server.addPlaylist(QStringLiteral("noowner"), QStringLiteral("Local Mix"), QString(), false, {QStringLiteral("s0-0-2")});
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Playlists &playlists = *f.playlists;

        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 3, waitMs);
        QCOMPARE(playlists.property("ownedPlaylists").toList().size(), 3);
        QCOMPARE(playlists.property("sharedCount").toInt(), 2);
        QVERIFY(playlists.property("revision").toInt() > 0);

        QVERIFY(playlists.isOwned(QStringLiteral("p1")));
        QVERIFY(playlists.isOwned(QStringLiteral("p2")));
        QVERIFY(playlists.isOwned(QStringLiteral("noowner")));
        QVERIFY(!playlists.isOwned(QStringLiteral("shared1")));
        QVERIFY(!playlists.isOwned(QStringLiteral("shared2")));
        QVERIFY(!playlists.isOwned(QStringLiteral("missing")));

        const QVariant p1Var = playlists.playlist(QStringLiteral("p1"));
        QVERIFY(p1Var.isValid());
        QCOMPARE(p1Var.value<Playlist>().name, QStringLiteral("Favourites mix"));
        QVERIFY(playlists.playlist(QStringLiteral("shared1")).isValid());
        QVERIFY(!playlists.playlist(QStringLiteral("missing")).isValid());
    }

    void createPlaylistAndVariantsWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Playlists &playlists = *f.playlists;
        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 2, waitMs);

        QSignalSpy created(&playlists, &Rust::Playlists::playlistCreated);
        QSignalSpy messages(&playlists, &Rust::Playlists::message);

        playlists.createPlaylist(QStringLiteral("  Road Trip  "), true, {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")});
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        const QString newId = created.constFirst().at(0).toString();
        const QString newName = created.constFirst().at(1).toString();
        QCOMPARE(newName, QStringLiteral("Road Trip"));
        QCOMPARE(messages.size(), 1);
        QVERIFY(messages.constFirst().at(0).toString().contains(QStringLiteral("Road Trip")));

        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 3, waitMs);
        const Playlist pl = playlists.playlist(newId).value<Playlist>();
        QCOMPARE(pl.name, QStringLiteral("Road Trip"));
        QCOMPARE(pl.owner, server.user);
        QVERIFY(pl.isPublic);
        QCOMPARE(pl.songCount, 2);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(newId), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")}), waitMs);

        // Create playlist with one song.
        playlists.createPlaylistWithSong(QStringLiteral("Single Song"), false, QVariant::fromValue(makeSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 2, waitMs);
        const QString singleId = created.at(1).at(0).toString();
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(singleId), (QStringList{QStringLiteral("s0-0-1")}), waitMs);

        // Create playlist from a library list (album al0-0 has 3 songs).
        playlists.createPlaylistFromList(QStringLiteral("From Album"), false, {{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 3, waitMs);
        const QString albumPlId = created.at(2).at(0).toString();
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(albumPlId).size(), 3, waitMs);

        // Create playlist from the play queue.
        f.playback->playSongList(songVariants({makeSong(QStringLiteral("s1-0-0")), makeSong(QStringLiteral("s1-0-1"))}));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getQueue()->property("count").toInt() == 2, waitMs);
        playlists.createPlaylistFromQueue(QStringLiteral("From Queue"), false);
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 4, waitMs);
        const QString queuePlId = created.at(3).at(0).toString();
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(queuePlId), (QStringList{QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")}), waitMs);
    }

    void addRemoveMoveRenameSetPublicAndDeleteWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Playlists &playlists = *f.playlists;
        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 2, waitMs);

        QSignalSpy messages(&playlists, &Rust::Playlists::message);
        QSignalSpy renamed(&playlists, &Rust::Playlists::playlistRenamed);
        QSignalSpy deleted(&playlists, &Rust::Playlists::playlistDeleted);

        // p2 starts empty. Add one song.
        playlists.addSong(QStringLiteral("p2"), QVariant::fromValue(makeSong(QStringLiteral("s0-0-0"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(QStringLiteral("p2")), (QStringList{QStringLiteral("s0-0-0")}), waitMs);

        // Add a list of songs from album al1-0 (s1-0-0, s1-0-1, s1-0-2).
        playlists.addList(QStringLiteral("p2"), {{QStringLiteral("albumId"), QStringLiteral("al1-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(QStringLiteral("p2")),
                                  (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-0-2")}),
                                  waitMs);

        // Remove song at index 1 (s1-0-0).
        playlists.removeSongAt(QStringLiteral("p2"), 1);
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(QStringLiteral("p2")),
                                  (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-0-2")}),
                                  waitMs);

        // Move song from index 2 (s1-0-2) to index 0.
        const int hitsBefore = server.hits(QStringLiteral("/rest/createPlaylist"));
        playlists.moveSong(QStringLiteral("p2"), 2, 0);
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/createPlaylist")), hitsBefore + 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlaylistSongs(QStringLiteral("p2")),
                                  (QStringList{QStringLiteral("s1-0-2"), QStringLiteral("s0-0-0"), QStringLiteral("s1-0-1")}),
                                  waitMs);

        // Rename p2.
        playlists.rename(QStringLiteral("p2"), QStringLiteral("  New Name  "));
        QTRY_COMPARE_WITH_TIMEOUT(renamed.size(), 1, waitMs);
        QCOMPARE(renamed.constFirst().at(0).toString(), QStringLiteral("p2"));
        QCOMPARE(renamed.constFirst().at(1).toString(), QStringLiteral("New Name"));
        QTRY_COMPARE_WITH_TIMEOUT(playlists.playlist(QStringLiteral("p2")).value<Playlist>().name, QStringLiteral("New Name"), waitMs);

        // Set public state to false, then true.
        playlists.setPublic(QStringLiteral("p2"), false);
        QTRY_VERIFY_WITH_TIMEOUT(!playlists.playlist(QStringLiteral("p2")).value<Playlist>().isPublic, waitMs);
        playlists.setPublic(QStringLiteral("p2"), true);
        QTRY_VERIFY_WITH_TIMEOUT(playlists.playlist(QStringLiteral("p2")).value<Playlist>().isPublic, waitMs);

        // Delete p2.
        playlists.remove(QStringLiteral("p2"));
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), QStringLiteral("p2"));
        QTRY_VERIFY_WITH_TIMEOUT(!playlists.playlist(QStringLiteral("p2")).isValid(), waitMs);
        QCOMPARE(playlists.property("ownedCount").toInt(), 1);
    }

    void copyCodeSaveToFileAndQueueSharingImportWork()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Playlists &playlists = *f.playlists;
        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 2, waitMs);

        QSignalSpy messages(&playlists, &Rust::Playlists::message);
        QSignalSpy errors(&playlists, &Rust::Playlists::errorOccurred);

        // p1 has songs s0-0-1, s0-0-0 and name "Favourites mix".
        QGuiApplication::clipboard()->clear();
        playlists.copyCode(QStringLiteral("p1"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, waitMs);
        QCOMPARE(messages.constFirst().at(0).toString(), QStringLiteral("Playlist code copied"));
        const QString code = QGuiApplication::clipboard()->text();
        QVERIFY(code.startsWith(QLatin1String("flutterplay-playlist:1:")));

        // Save p1 to a file.
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QUrl fileUrl = QUrl::fromLocalFile(dir.filePath(QStringLiteral("fav.flutterplay-playlist")));
        playlists.saveToFile(QStringLiteral("p1"), fileUrl);
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, waitMs);
        QCOMPARE(messages.at(1).at(0).toString(), QStringLiteral("Playlist saved"));

        QFile savedFile(fileUrl.toLocalFile());
        QVERIFY(savedFile.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(savedFile.readAll()).trimmed(), code);

        // Empty playlist p2 cannot be exported.
        playlists.copyCode(QStringLiteral("p2"));
        QTRY_COMPARE_WITH_TIMEOUT(errors.size(), 1, waitMs);
        QVERIFY(!errors.constFirst().at(0).toString().isEmpty());

        // Import the playlist code with QueueSharing.
        Rust::QueueSharing *sharing = f.playback->getSharing();
        QVERIFY(sharing);
        QVERIFY(sharing->load(code));
        QTRY_COMPARE_WITH_TIMEOUT(sharing->stateValue(), Rust::QueueSharing::State::Ready, waitMs);
        QCOMPARE(sharing->importedNameValue(), QStringLiteral("Favourites mix"));
        QCOMPARE(sharing->resolvedSongIds(), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));

        sharing->reset();
        QVERIFY(sharing->importedNameValue().isEmpty());
        QVERIFY(sharing->resolvedSongIds().isEmpty());
    }

    /// The writes of a playlist in offline mode give the notice OfflineNotPossible in the core. The Rust object ignores that notice:
    /// the C++ class showed no text for it, so no message and no error come (not a case of tst_playlists.cpp).
    void offlineWritesGiveNoMessageAndNoCall()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::Playlists &playlists = *f.playlists;
        QTRY_COMPARE_WITH_TIMEOUT(playlists.property("ownedCount").toInt(), 2, waitMs);
        QVERIFY(f.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(f.session->offlineModeOf()->getOffline(), 10'000);
        QSignalSpy messages(&playlists, &Rust::Playlists::message);
        QSignalSpy errors(&playlists, &Rust::Playlists::errorOccurred);
        const int hitsBefore = server.hits(QStringLiteral("/rest/updatePlaylist"));

        playlists.addSong(QStringLiteral("p2"), QVariant::fromValue(makeSong(QStringLiteral("s0-0-0"))));
        QTest::qWait(500);
        QCOMPARE(messages.size(), 0);
        QCOMPARE(errors.size(), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/updatePlaylist")), hitsBefore);
    }

    /// The Rust object has the contract of the C++ class (Playlists.json: the properties, the methods, and the signals).
    void theContractOfPlaylistsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Playlists.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Playlists.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Playlists::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_MAIN(TestPlaylistsRs)
#include "tst_playlists.moc"
