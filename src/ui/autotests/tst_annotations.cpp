// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_annotations.cpp to the Rust object Annotations (crate flutterplay_desktop, module annotations). The
// core runs on the fake server, as in the application. The case names are the names of tst_annotations.cpp. The queue, the controller,
// and the search results are the Rust objects. The library cache is read through the test hooks of the crate (testing.rs).
//
// DIFFERENCES FROM tst_annotations.cpp (see the report of the slice):
//  - The Rust objects change when the core answers, so the checks that follow a mark wait (QTRY) for the value.
//  - The Rust controller has no playBegan signal (src/ui/autotests/contracts/PlaybackController.rust-omit.json, entry playBegan).
//    The count is replaced by a proxy: the URL of the file that plays and the position stay as they were (a new start would reset the
//    position). The check of currentSongChanged stays.
//  - The refusal of a star and of a rating comes after a delay (latency 300 ms in aFailedStarIsRolledBackWithAMessage,
//    aFailedUnstarPutsTheStarBack, and aFailedRatingGoesBackToTheEarlierRating). The C++ checks read the new value at once, and the
//    Rust objects get the value from the core later. The delay keeps the new value visible for the check.
//  - The case theStarOfASongOfAGroupTogglesAndRollsBack is in tst_playback.cpp. The queue of the C++ test has a bare song (an id only). In
//    the Rust test a device of the C++ group code (CppDevice) hosts a group and puts a bare song in its queue, and the Rust device joins:
//    a song of a group is bare. The delay of the refusal is the same as above.
#include "flutterplay_desktop/src/annotations.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/library_model.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/search.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/autotests/groupdevice.h"
#include "ui/shim/enums.h"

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
using SearchState = Rust::Search::SearchState;
constexpr int waitMs = 15'000;

/// A song of the fake server, as the test makes it (the same values as tst_annotations.cpp).
Song song(int index)
{
    Song result;
    result.id = QStringLiteral("s0-0-%1").arg(index);
    result.title = QStringLiteral("Title %1").arg(index);
    return result;
}

/// The star text of an item of the library cache (0 song, 1 album, 2 artist). Empty when the item is not starred.
QString cachedStar(const QString &id, int kind = 0)
{
    const std::string key = id.toStdString();
    return QString::fromStdString(std::string(library_starred_at(kind, ::rust::Str(key))));
}

bool cachedStarred(const QString &id, int kind = 0)
{
    return !cachedStar(id, kind).isEmpty();
}

/// The URL of the file that the scripted player plays now. Empty when nothing plays.
QString currentUrl()
{
    return QString::fromStdString(std::string(scripted_current_url()));
}

/// The rating of a song of the library cache.
int cachedRating(const QString &id)
{
    const std::string key = id.toStdString();
    return library_rating(::rust::Str(key));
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

class TestAnnotationsRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    /// The application of a test: a backend, the playback object, the search, and the annotations, on one core.
    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Search> search;
        std::unique_ptr<Rust::Annotations> annotations;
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
        f.search = std::make_unique<Rust::Search>();
        f.annotations = std::make_unique<Rust::Annotations>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

    static Rust::PlayQueueModel &queueOf(Fixture &f)
    {
        return *f.playback->getQueue();
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    /// The song at the row of the queue.
    static Song queueSong(Fixture &f, int row)
    {
        return queueOf(f).item(row).value<Song>();
    }

    /// The song that plays now.
    static Song currentSong(Fixture &f)
    {
        return controllerOf(f).property("currentSong").value<Song>();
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

    void aStarShowsAtOnceInTheQueueAndGoesToTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QSignalSpy songChanged(&controllerOf(f), &Rust::PlaybackController::currentSongChanged);
        QSignalSpy infoChanged(&controllerOf(f), &Rust::PlaybackController::currentSongInfoChanged);
        const QString urlBefore = currentUrl();
        const qint64 positionBefore = controllerOf(f).property("positionMs").toLongLong();

        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        // The queue shows the star before the cache or the server has done anything.
        QTRY_VERIFY_WITH_TIMEOUT(queueSong(f, 0).isStarred(), waitMs);
        QVERIFY(!queueSong(f, 1).isStarred());
        QTRY_COMPARE_WITH_TIMEOUT(infoChanged.size(), 1, waitMs);
        QVERIFY(currentSong(f).isStarred());
        // The song is the same song. The playback goes on and does not start again (proxy of the playBegan count, see the header).
        QCOMPARE(songChanged.size(), 0);
        QCOMPARE(currentUrl(), urlBefore);
        QVERIFY(controllerOf(f).property("positionMs").toLongLong() >= positionBefore);
        QVERIFY(controllerOf(f).property("playing").toBool());

        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(cachedStarred(QStringLiteral("s0-0-1")), waitMs);
        QVERIFY(f.annotations->getErrorMessage().isEmpty());

        f.annotations->setStarred(QVariant::fromValue(song(1)), false);
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).isStarred(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!cachedStarred(QStringLiteral("s0-0-1")), waitMs);
    }

    void aListOfStarredSongsFollowsTheChange()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::LibraryModel model;
        model.setLibrary(f.session->libraryOf());
        model.setEntity(QStringLiteral("song"));
        model.setStarredOnly(true);
        model.fetchMore(QModelIndex()); // A view asks for the first page.
        QTRY_COMPARE_WITH_TIMEOUT(model.getTotalCount(), 1, waitMs); // The fake server starts with one starred song.

        f.annotations->setStarred(QVariant::fromValue(song(3)), true);
        QTRY_COMPARE_WITH_TIMEOUT(model.getTotalCount(), 2, waitMs);
        f.annotations->setStarred(QVariant::fromValue(song(3)), false);
        QTRY_COMPARE_WITH_TIMEOUT(model.getTotalCount(), 1, waitMs);
    }

    void albumsAndArtistsCanBeStarred()
    {
        FakeNavidrome server(2, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Album album;
        album.id = QStringLiteral("al1-0");
        album.name = QStringLiteral("An album");
        Artist artist;
        artist.id = QStringLiteral("ar1");
        artist.name = QStringLiteral("An artist");

        f.annotations->setStarred(QVariant::fromValue(album), true);
        f.annotations->setStarred(QVariant::fromValue(artist), true);
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("al1-0")) && server.starredIds.contains(QStringLiteral("ar1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(cachedStarred(QStringLiteral("al1-0"), 1), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(cachedStarred(QStringLiteral("ar1"), 2), waitMs);

        f.annotations->setStarred(QVariant::fromValue(album), false);
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(QStringLiteral("al1-0")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!cachedStarred(QStringLiteral("al1-0"), 1), waitMs);
    }

    void aRatingShowsAtOnceAndGoesToTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);

        f.annotations->setRating(QVariant::fromValue(song(1)), 4);
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 4, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(currentSong(f).rating, 4, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 4, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-1")), 4, waitMs);

        f.annotations->setRating(QVariant::fromValue(song(1)), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-1")), 0, waitMs);
        // The rating is a song feature only.
        Album album;
        album.id = QStringLiteral("al0-0");
        f.annotations->setRating(QVariant::fromValue(album), 3);
        QTest::qWait(200);
        QVERIFY(!server.ratings.contains(QStringLiteral("al0-0")));
    }

    void searchResultsShowTheChange()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.search->search(QStringLiteral("Song 0000-0-02"));
        QTRY_COMPARE_WITH_TIMEOUT(f.search->getState(), SearchState::Done, waitMs);
        QCOMPARE(f.search->songsList().size(), 1);
        const Song found = f.search->songsList().first().value<Song>();
        QCOMPARE(found.id, QStringLiteral("s0-0-2"));
        QVERIFY(!found.isStarred());

        QSignalSpy results(f.search.get(), &Rust::Search::resultsChanged);
        f.annotations->setStarred(QVariant::fromValue(found), true);
        QTRY_VERIFY_WITH_TIMEOUT(f.search->songsList().first().value<Song>().isStarred(), waitMs);
        QCOMPARE(results.size(), 1);
        f.annotations->setRating(QVariant::fromValue(found), 5);
        QTRY_COMPARE_WITH_TIMEOUT(f.search->songsList().first().value<Song>().rating, 5, waitMs);
    }

    void aFailedStarIsRolledBackWithAMessage()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        f.search->search(QStringLiteral("Song 0000-0-01"));
        QTRY_COMPARE_WITH_TIMEOUT(f.search->getState(), SearchState::Done, waitMs);
        QSignalSpy errors(f.annotations.get(), &Rust::Annotations::errorChanged);

        // The refusal comes after a delay, so the star stays visible long enough for the check (see the header).
        server.latencyMs = 300;
        server.failingEndpoint = QStringLiteral("star");
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QTRY_VERIFY_WITH_TIMEOUT(queueSong(f, 0).isStarred(), waitMs); // The change shows first.
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        // Everything is as before: the queue, the search results, and the cache.
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).isStarred(), waitMs);
        // The song that plays gets the copy of the core in a later update than the refusal.
        QTRY_VERIFY_WITH_TIMEOUT(!currentSong(f).isStarred(), waitMs);
        QVERIFY(!f.search->songsList().first().value<Song>().isStarred());
        QTRY_VERIFY_WITH_TIMEOUT(!cachedStarred(QStringLiteral("s0-0-1")), waitMs);
        QVERIFY(f.annotations->getErrorMessage().contains(QStringLiteral("Title 1")));
        QVERIFY(f.annotations->getErrorMessage().contains(QStringLiteral("favorites")));
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));

        f.annotations->dismissError();
        QVERIFY(f.annotations->getErrorMessage().isEmpty());
        QVERIFY(errors.size() >= 2);
    }

    void aFailedUnstarPutsTheStarBack()
    {
        FakeNavidrome server(1, 1, 5); // The song s0-0-0 is starred on the server from the start.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(cachedStarred(QStringLiteral("s0-0-0")));
        f.playback->playSongList({library_song(::rust::Str("s0-0-0"))});
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QVERIFY(queueSong(f, 0).isStarred());

        // The refusal comes after a delay, so the removed star stays visible long enough for the check (see the header).
        server.latencyMs = 300;
        server.failingEndpoint = QStringLiteral("unstar");
        f.annotations->setStarred(QVariant::fromValue(queueSong(f, 0)), false);
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).isStarred(), waitMs); // The change shows first.
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(queueSong(f, 0).isStarred(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(cachedStarred(QStringLiteral("s0-0-0")), waitMs);
        QVERIFY(f.annotations->getErrorMessage().contains(QStringLiteral("removed")));
    }

    void theStarOfASongOfAGroupTogglesAndRollsBack()
    {
        FakeNavidrome server(1, 1, 5);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        MemoryCredentialStore hostCredentials;
        CppDevice host(server, hostCredentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Flutterplay::GroupMode::Equal));
        // A song of a group is bare: it has the id and the text of the other device. The core reads the rest from the library.
        Song bare;
        bare.id = QStringLiteral("s0-0-1");
        bare.title = QStringLiteral("Song 1");
        host.group()->add(bare);
        f.playback->getGroup()->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getGroup()->inGroupValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).albumId.isEmpty(), waitMs);
        QVERIFY(!queueSong(f, 0).isStarred());
        // The other data of the song come from the library (the C++ test sets them in the bare song).
        const qint64 duration = queueSong(f, 0).durationMs;
        QVERIFY(duration > 0);

        f.annotations->setStarred(QVariant::fromValue(queueSong(f, 0)), true);
        QTRY_VERIFY_WITH_TIMEOUT(queueSong(f, 0).isStarred(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);

        // A failed call: the heart goes back, and the other data of the song stays. The refusal comes after a delay (see the header).
        server.latencyMs = 300;
        server.failingEndpoint = QStringLiteral("unstar");
        f.annotations->setStarred(QVariant::fromValue(queueSong(f, 0)), false);
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).isStarred(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(queueSong(f, 0).isStarred(), waitMs);
        QCOMPARE(queueSong(f, 0).albumId, QStringLiteral("al0-0"));
        QCOMPARE(queueSong(f, 0).durationMs, duration);
    }

    void aFailedRatingGoesBackToTheEarlierRating()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        f.annotations->setRating(QVariant::fromValue(song(2)), 2);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-2")), 2, waitMs);

        // The refusal comes after a delay, so the new value stays visible long enough for the check (the C++ check was at once).
        server.latencyMs = 300;
        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations->setRating(QVariant::fromValue(song(2)), 5);
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 5, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-2")), 2, waitMs);
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-2")), 2);
    }

    void aServerThatIsDownGivesAMessageWithTheReason()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        server.offline = true;
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        QVERIFY(f.annotations->getErrorMessage().contains(QStringLiteral("503")));
        QTRY_VERIFY_WITH_TIMEOUT(!queueSong(f, 0).isStarred(), waitMs);
    }

    void aNewMarkClearsTheEarlierMessage()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        server.failingEndpoint = QStringLiteral("star");
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        server.failingEndpoint.clear();
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QVERIFY(f.annotations->getErrorMessage().isEmpty());
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
    }

    void rapidRatingsGoOutInOrderAndCollapseToTheLastOne()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        server.latencyMs = 150;
        for (int rating = 1; rating <= 4; ++rating) {
            f.annotations->setRating(QVariant::fromValue(song(1)), rating);
        }
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 4, waitMs);
        QTest::qWait(500);
        // The first call is in flight alone. The newer values wait and the last one goes out after it.
        QCOMPARE(server.annotationCalls, (QStringList{QStringLiteral("setRating s0-0-1 1"), QStringLiteral("setRating s0-0-1 4")}));
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-1")), 4, waitMs);
        QVERIFY(f.annotations->getErrorMessage().isEmpty());
    }

    void rapidStarsGoOutInOrderAndCollapseToTheLastOne()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        server.latencyMs = 150;
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        f.annotations->setStarred(QVariant::fromValue(song(1)), false);
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        f.annotations->setStarred(QVariant::fromValue(song(1)), false);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 2, waitMs);
        QTest::qWait(500);
        QCOMPARE(server.annotationCalls, (QStringList{QStringLiteral("star s0-0-1"), QStringLiteral("unstar s0-0-1")}));
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));
        QTRY_VERIFY_WITH_TIMEOUT(!cachedStarred(QStringLiteral("s0-0-1")), waitMs);
    }

    void aFailedFirstCallDoesNotUndoANewerRating()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations->setRating(QVariant::fromValue(song(1)), 2);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 1, waitMs);
        server.failingEndpoint.clear(); // The first call is in flight and will fail. The next call works.
        f.annotations->setRating(QVariant::fromValue(song(1)), 5);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 5, waitMs);
        QTest::qWait(500);
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 5, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-1")), 5, waitMs);
        QVERIFY(f.annotations->getErrorMessage().isEmpty());
    }

    void aRollbackGoesToTheLastValueThatTheServerHas()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        f.annotations->setRating(QVariant::fromValue(song(1)), 3);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 3, waitMs);

        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations->setRating(QVariant::fromValue(song(1)), 1);
        f.annotations->setRating(QVariant::fromValue(song(1)), 5);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
        QTest::qWait(500);
        // Both calls failed. The server still has 3, so the song goes back to 3, not to 1.
        QTRY_COMPARE_WITH_TIMEOUT(queueSong(f, 0).rating, 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedRating(QStringLiteral("s0-0-1")), 3, waitMs);
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-1")), 3);
    }

    void aFailedFirstStarDoesNotUndoANewerUnstar()
    {
        FakeNavidrome server(1, 1, 5); // The song s0-0-0 is starred on the server from the start.
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        const QString id = QStringLiteral("s0-0-0");
        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("unstar");
        f.annotations->setStarred(QVariant::fromValue(song(0)), false);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 1, waitMs);
        server.failingEndpoint.clear();
        f.annotations->setStarred(QVariant::fromValue(song(0)), true);
        f.annotations->setStarred(QVariant::fromValue(song(0)), false);
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(id), waitMs);
        QTest::qWait(500);
        QTRY_VERIFY_WITH_TIMEOUT(!cachedStarred(id), waitMs);
        QVERIFY(f.annotations->getErrorMessage().isEmpty());
    }

    void anItemWithoutAnIdOrOfAnotherTypeDoesNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        const int starsBefore = server.starredIds.size();
        f.annotations->setStarred(QVariant::fromValue(Song()), true);
        f.annotations->setStarred(QVariant(QStringLiteral("text")), true);
        f.annotations->setStarred(QVariant(), true);
        QTest::qWait(300);
        QCOMPARE(server.starredIds.size(), starsBefore);
        QCOMPARE(server.hits(QStringLiteral("/rest/star")), 0);
    }

    /// The Rust object has the contract of the C++ class (Annotations.json: the error text, the methods, and the signal).
    void theContractOfAnnotationsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Annotations.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Annotations.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Annotations::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_MAIN(TestAnnotationsRs)
#include "tst_annotations.moc"
