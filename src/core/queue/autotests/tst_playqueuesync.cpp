// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/api/httptransport.h"
#include "core/queue/playqueuesync.h"
#include "testing/fakenavidrome.h"

#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

Q_DECLARE_METATYPE(Araeplay::ServerPlayQueue)
Q_DECLARE_METATYPE(Araeplay::ApiError)

namespace
{
QList<Song> songs(const QStringList &ids)
{
    QList<Song> result;
    for (const QString &id : ids) {
        Song song;
        song.id = id;
        song.title = id;
        result.append(song);
    }
    return result;
}

const QStringList kIds{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")};
} // namespace

class TestPlayQueueSync : public QObject
{
    Q_OBJECT

private:
    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};

    // A short delay keeps the tests fast. The default delays are 2 s and 15 s.
    static PlayQueueSync::Timing fastTiming()
    {
        return PlayQueueSync::Timing{80, 250};
    }

    std::unique_ptr<SubsonicClient> makeClient(const FakeNavidrome &server)
    {
        return std::make_unique<SubsonicClient>(ServerProfile{server.url(), server.user}, server.password, &m_transport);
    }

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<Araeplay::ServerPlayQueue>();
        qRegisterMetaType<Araeplay::ApiError>();
    }

    void defaultTimingFollowsTheDesign()
    {
        const PlayQueueSync::Timing timing;
        QCOMPARE(timing.saveDelayMs, 2000);
        QCOMPARE(timing.positionIntervalMs, 15000);
    }

    void restoreGivesTheStoredQueue_data()
    {
        QTest::addColumn<bool>("indexBased");
        QTest::newRow("index based") << true;
        QTest::newRow("by song id") << false;
    }

    void restoreGivesTheStoredQueue()
    {
        QFETCH(bool, indexBased);
        FakeNavidrome server(1, 1, 3);
        server.indexBasedQueue = indexBased;
        server.playQueue = {kIds, 1, 42000, QStringLiteral("2026-11-05T00:00:00Z"), QStringLiteral("other app")};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());

        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));
        const auto stored = restored.first().first().value<ServerPlayQueue>();
        QCOMPARE(stored.songs.size(), 3);
        QCOMPARE(stored.songs.at(1).id, QStringLiteral("s0-0-1"));
        // The OpenSubsonic answer holds the ReplayGain object of the fake server, with the base gain and the fallback gain.
        const auto gain = FakeNavidrome::replayGainOf(0, 1);
        QVERIFY(gain.has_value());
        QCOMPARE(stored.songs.at(1).replayGainTrackGain, gain->trackGain);
        QCOMPARE(stored.songs.at(1).replayGainAlbumPeak, gain->albumPeak);
        QCOMPARE(stored.songs.at(1).replayGainBaseGain, 0.0);
        QCOMPARE(stored.songs.at(1).replayGainFallbackGain, FakeNavidrome::kFallbackGain);
        QCOMPARE(stored.currentIndex, 1);
        QCOMPARE(stored.positionMs, 42000);
        QCOMPARE(stored.changedBy, QStringLiteral("other app"));
        QCOMPARE(server.hits(indexBased ? QStringLiteral("/rest/getPlayQueueByIndex") : QStringLiteral("/rest/getPlayQueue")), 1);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void applyingTheRestoredQueueDoesNotWriteItBack()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 2, 1000, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });

        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));
        QCOMPARE(queue.count(), 3);
        QCOMPARE(queue.currentIndex(), 2);
        QTest::qWait(400);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void aQueueChangeIsWrittenOnceAfterTheDelay()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        sync.restore();
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10000);
        QTest::qWait(50);

        queue.append(songs({kIds.at(0)}));
        queue.append(songs({kIds.at(1)}));
        queue.append(songs({kIds.at(2)}));
        QCOMPARE(server.playQueueSaves, 0);
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.ids, kIds);
        QCOMPARE(server.playQueue.current, 0);
        QCOMPARE(server.playQueue.changedBy, QStringLiteral("araeplay"));
    }

    void aSuspendedSyncWritesNothingAndResumesWithTheNextChange()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        sync.restore();
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10000);
        QTest::qWait(50);

        sync.setSuspended(true);
        QVERIFY(sync.isSuspended());
        queue.append(songs({kIds.at(0)}));
        sync.setPlaying(false); // A pause writes at once, but not while the sync is suspended.
        QTest::qWait(600);
        QCOMPARE(server.playQueueSaves, 0);

        // A pending write ends with the suspend.
        sync.setSuspended(false);
        QTest::qWait(600);
        QCOMPARE(server.playQueueSaves, 0);

        // Only a change after the resume starts a write. That write holds the whole current queue.
        queue.append(songs({kIds.at(1)}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.ids, (QStringList{kIds.at(0), kIds.at(1)}));
    }

    void aChangeOfTheCurrentSongIsWritten()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));

        sync.setPositionMs(9000);
        queue.setCurrentIndex(2);
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.current, 2);
        // A new current song starts at the beginning.
        QCOMPARE(server.playQueue.position, 0);
    }

    void pauseWritesThePositionAtOnce()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 1, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, PlayQueueSync::Timing{60000, 60000});
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));

        sync.setPlaying(true);
        sync.setPositionMs(12345);
        QCOMPARE(server.playQueueSaves, 0);
        sync.setPlaying(false);
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.position, 12345);
        QCOMPARE(server.playQueue.current, 1);
    }

    void playbackWritesThePositionAtAnInterval()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, PlayQueueSync::Timing{60000, 150});
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));

        sync.setPlaying(true);
        sync.setPositionMs(5000);
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves >= 2, 10000);
        QCOMPARE(server.playQueue.position, 5000);
        // After the stop of the playback, the writes at the interval end.
        sync.setPlaying(false);
        QTRY_VERIFY_WITH_TIMEOUT(!sync.isSaving(), 10000);
        const int saves = server.playQueueSaves;
        QTest::qWait(500);
        QCOMPARE(server.playQueueSaves, saves);
    }

    void withoutRestoreTheFirstChangeIsWritten()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        QSignalSpy restored(&sync, &PlayQueueSync::restored);

        sync.skipRestore();
        QTest::qWait(300);
        // The stored queue stays as it is until the local queue changes.
        QCOMPARE(server.playQueueSaves, 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getPlayQueue")), 0);
        QVERIFY(restored.isEmpty());
        queue.replace({Song{.id = QStringLiteral("s0-0-2")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.ids, QStringList{QStringLiteral("s0-0-2")});
    }

    void aNewIntervalChangesTheWritesWhileASongPlays()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, PlayQueueSync::Timing{60000, 60000});
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));

        sync.setPlaying(true);
        QTest::qWait(400);
        QCOMPARE(server.playQueueSaves, 0);
        sync.setPositionIntervalMs(150);
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves >= 2, 10000);
    }

    void clearingTheQueueClearsTheStoredQueue()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));

        queue.clear();
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QVERIFY(server.playQueue.ids.isEmpty());
    }

    void nothingIsWrittenBeforeTheRestoreHasWorked()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        server.failingEndpoint = QStringLiteral("getPlayQueueByIndex");
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());

        QSignalSpy failed(&sync, &PlayQueueSync::restoreFailed);
        sync.restore();
        QVERIFY(failed.wait(10000));
        // The queue is empty. A write would erase the stored queue.
        queue.append(songs({QStringLiteral("s0-0-0")}));
        sync.setPlaying(true);
        sync.setPlaying(false);
        QTest::qWait(400);
        QCOMPARE(server.playQueueSaves, 0);
        QCOMPARE(server.playQueue.ids, kIds);
    }

    void theLocalCopyFollowsTheRestoredQueueAndEachServerWrite()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        QList<QStringList> copies;
        sync.setLocalSaveFunction([&copies](const QStringList &ids, int, qint64) {
            copies.append(ids);
        });
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));
        // The restored queue goes to the local copy. It is not a change of the user, so the server gets no write.
        QTest::qWait(300);
        QCOMPARE(copies, (QList<QStringList>{kIds}));
        QCOMPARE(server.playQueueSaves, 0);

        queue.append(songs({QStringLiteral("s0-0-2")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(copies.size(), 2);
        QCOMPARE(copies.last(), server.playQueue.ids);
    }

    void aSuspendedSyncWritesNoLocalCopy()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        int copies = 0;
        sync.setLocalSaveFunction([&copies](const QStringList &, int, qint64) {
            ++copies;
        });
        sync.skipRestore();
        sync.setSuspended(true);
        queue.append(songs({QStringLiteral("s0-0-1")}));
        sync.setPlaying(true);
        sync.setPlaying(false);
        QTest::qWait(400);
        QCOMPARE(copies, 0);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void theLocalCopyFillsTheQueueWhenTheServerCannotBeRead()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, QStringLiteral("other app")};
        server.failingEndpoint = QStringLiteral("getPlayQueueByIndex");
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        QList<QStringList> copies;
        sync.setLocalSaveFunction([&copies](const QStringList &ids, int, qint64) {
            copies.append(ids);
        });
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy failed(&sync, &PlayQueueSync::restoreFailed);
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(failed.wait(10000));

        const QStringList copyIds{QStringLiteral("c1"), QStringLiteral("c2")};
        sync.useLocalCopy(ServerPlayQueue{songs(copyIds), 1, 500, {}, {}});
        QCOMPARE(restored.count(), 1);
        QCOMPARE(queue.currentIndex(), 1);
        QVERIFY(!sync.isEnabled());
        // The restored queue is not a change of the user. The server stays as it is.
        QTest::qWait(300);
        QVERIFY(copies.isEmpty());
        QCOMPARE(server.playQueueSaves, 0);

        // A change of the user goes to the local copy only.
        queue.append(songs({QStringLiteral("c3")}));
        QTRY_COMPARE_WITH_TIMEOUT(copies.size(), 1, 10000);
        QCOMPARE(copies.first(), (QStringList{QStringLiteral("c1"), QStringLiteral("c2"), QStringLiteral("c3")}));
        QCOMPARE(server.playQueueSaves, 0);
    }

    void theServerQueueReplacesAnUntouchedLocalCopyWhenTheServerIsBack()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 2, 0, {}, QStringLiteral("other app")};
        server.failingEndpoint = QStringLiteral("getPlayQueueByIndex");
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        connect(&sync, &PlayQueueSync::restored, &queue, [&queue](const ServerPlayQueue &stored) {
            queue.replace(stored.songs, stored.currentIndex);
        });
        QSignalSpy failed(&sync, &PlayQueueSync::restoreFailed);
        sync.restore();
        QVERIFY(failed.wait(10000));
        sync.useLocalCopy(ServerPlayQueue{songs({QStringLiteral("c1")}), 0, 0, {}, {}});
        QCOMPARE(queue.count(), 1);

        server.failingEndpoint.clear();
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(restored.wait(10000));
        QVERIFY(sync.isEnabled());
        QCOMPARE(queue.count(), 3);
        QCOMPARE(queue.currentIndex(), 2);
    }

    void aChangeOfTheUserBeatsTheLocalCopyAndTheServerQueue()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, QStringLiteral("other app")};
        server.failingEndpoint = QStringLiteral("getPlayQueueByIndex");
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        QList<QStringList> copies;
        sync.setLocalSaveFunction([&copies](const QStringList &ids, int, qint64) {
            copies.append(ids);
        });
        QSignalSpy failed(&sync, &PlayQueueSync::restoreFailed);
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(failed.wait(10000));
        // The user changes the queue while the copy is read.
        queue.append(songs({QStringLiteral("u1")}));
        QCOMPARE(copies.size(), 0);
        sync.useLocalCopy(ServerPlayQueue{songs({QStringLiteral("c1")}), 0, 0, {}, {}});
        QCOMPARE(restored.count(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(copies.size(), 1, 10000);
        QCOMPARE(copies.first(), (QStringList{QStringLiteral("u1")}));

        // When the server is back, the change of the user is written to it.
        server.failingEndpoint.clear();
        sync.restore();
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.ids, (QStringList{QStringLiteral("u1")}));
        QCOMPARE(restored.count(), 0);
    }

    void anEmptyLocalCopyStartsTheLocalWrites()
    {
        FakeNavidrome server(1, 1, 3);
        server.failingEndpoint = QStringLiteral("getPlayQueueByIndex");
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        QList<QStringList> copies;
        sync.setLocalSaveFunction([&copies](const QStringList &ids, int, qint64) {
            copies.append(ids);
        });
        QSignalSpy failed(&sync, &PlayQueueSync::restoreFailed);
        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QVERIFY(failed.wait(10000));
        sync.useLocalCopy(ServerPlayQueue());
        QCOMPARE(restored.count(), 0);
        queue.append(songs({QStringLiteral("u1")}));
        QTRY_COMPARE_WITH_TIMEOUT(copies.size(), 1, 10000);
    }

    void aLocalChangeBeforeTheAnswerWins()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {kIds, 0, 0, {}, {}};
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());

        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        queue.append(songs({QStringLiteral("s0-0-2")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(restored.count(), 0);
        QCOMPARE(server.playQueue.ids, (QStringList{QStringLiteral("s0-0-2")}));
    }

    void anEmptyStoredQueueGivesNoSignalAndAllowsWrites()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());

        QSignalSpy restored(&sync, &PlayQueueSync::restored);
        sync.restore();
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")), 1, 10000);
        QTest::qWait(100);
        queue.append(songs({QStringLiteral("s0-0-1")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(restored.count(), 0);
    }

    void aFailedWriteIsSentAgainAtTheNextChange()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        sync.restore();
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")), 1, 10000);
        QTest::qWait(100);

        server.failingEndpoint = QStringLiteral("savePlayQueueByIndex");
        QSignalSpy failed(&sync, &PlayQueueSync::saveFailed);
        queue.append(songs({QStringLiteral("s0-0-0")}));
        QVERIFY(failed.wait(10000));
        QCOMPARE(server.playQueueSaves, 0);

        server.failingEndpoint.clear();
        queue.append(songs({QStringLiteral("s0-0-1")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.ids.size(), 2);
    }

    void flushWritesAWaitingChangeAtOnce()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, PlayQueueSync::Timing{60000, 60000});
        sync.restore();
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")), 1, 10000);
        QTest::qWait(100);

        queue.append(songs({QStringLiteral("s0-0-1")}));
        QCOMPARE(server.playQueueSaves, 0);
        sync.flush();
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
    }

    void changesDuringAWriteGiveOneMoreWrite()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, PlayQueueSync::Timing{60000, 60000});
        sync.restore();
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")), 1, 10000);
        QTest::qWait(100);

        queue.append(songs({QStringLiteral("s0-0-0")}));
        sync.flush();
        QVERIFY(sync.isSaving());
        queue.append(songs({QStringLiteral("s0-0-1")}));
        sync.flush(); // The first write is still on its way.
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 2, 10000);
        QCOMPARE(server.playQueue.ids.size(), 2);
    }

    void radioItemsAreNotSentToSavePlayQueue()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto client = makeClient(server);
        PlayQueueModel queue;
        PlayQueueSync sync(client.get(), &queue, fastTiming());
        sync.skipRestore();

        Song radio;
        radio.id = QStringLiteral("radio-1");
        radio.title = QStringLiteral("Jazz FM");
        radio.streamUrl = QStringLiteral("https://jazz.example/live");

        // A queue with only radio items sends nothing to savePlayQueue.
        queue.replace({radio}, 0);
        sync.flush();
        QTest::qWait(250);
        QCOMPARE(server.playQueueSaves, 0);

        // A mixed queue drops radio items and maps currentIndex to the kept songs.
        QList<Song> mixed = songs({QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")});
        mixed.insert(1, radio);
        queue.replace(mixed, 2);
        sync.flush();
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10000);
        QCOMPARE(server.playQueue.ids, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")}));
        QCOMPARE(server.playQueue.current, 1);
    }
};

QTEST_MAIN(TestPlayQueueSync)
#include "tst_playqueuesync.moc"
