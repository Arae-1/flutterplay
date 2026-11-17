// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server and temporary folders only.
#include "core/offline/writequeue.h"
#include "offlinefixture.h"

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::OfflineTesting;

namespace
{
constexpr qint64 kNow = 1'800'000'000'000;
const QString kSong = QStringLiteral("s0-0-0");
const QString kOtherSong = QStringLiteral("s0-0-1");

QList<WriteRow> allRows(LibraryStore &store)
{
    return WriteQueueStore(store).rowsAfter(0, 100000);
}
} // namespace

class TestWriteQueue : public QObject
{
    Q_OBJECT

private:
    struct Setup {
        Setup()
            : mode(&f.transport)
            , queue(&f.library, f.client.get(), &mode)
        {
            mode.setClient(f.client.get());
            queue.setTimings(30, 1);
            // The songs must be in the library cache for the local change of a star or a rating.
            f.read<bool>([songs = QList<Song>{f.songOf(kSong), f.songOf(kOtherSong)}](LibraryStore &store) {
                return store.upsertSongs(songs, 1);
            });
        }
        int rows()
        {
            return f.read<int>([](LibraryStore &store) {
                return WriteQueueStore(store).counts().total;
            });
        }
        bool waitForRows(int count)
        {
            return waitFor([&]() {
                return queue.pendingCount() == count && rows() == count;
            });
        }
        void goOffline()
        {
            mode.setManualOffline(true);
        }
        /// Leave offline mode and send the queue.
        void goOnlineAndFlush()
        {
            mode.goOnline();
            QVERIFY(waitFor([&]() {
                return !mode.isOffline();
            }));
            queue.flush();
        }
        Fixture f;
        OfflineMode mode;
        WriteQueue queue;
    };

    static bool call(Setup &s, const std::function<void(WriteQueue::Done)> &start, ApiResult<Nothing> *out = nullptr)
    {
        std::optional<ApiResult<Nothing>> result;
        start([&result](ApiResult<Nothing> value) {
            result = std::move(value);
        });
        const bool done = waitFor([&result]() {
            return result.has_value();
        });
        if (done && out) {
            *out = *result;
        }
        return done;
    }

private Q_SLOTS:
    void anOnlineScrobbleGoesToTheServerAndNotIntoTheQueue()
    {
        Setup s;
        ApiResult<Nothing> result{ApiError{}};
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 1'234'567, &s.f.probe, done); }, &result));
        QVERIFY(result.ok());
        QCOMPARE(s.f.server.scrobbles.size(), 1);
        QCOMPARE(s.f.server.scrobbles.first().playedAtMs, 1'234'567);
        QVERIFY(s.f.server.scrobbles.first().submission);
        QCOMPARE(s.rows(), 0);
    }

    void scrobblesMadeOfflineKeepTheirPlayTimeAndGoOutInOrder()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 1000, &s.f.probe, done); }));
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kOtherSong, 2000, &s.f.probe, done); }));
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 3000, &s.f.probe, done); }));
        QVERIFY(s.waitForRows(3));
        QVERIFY(s.f.server.scrobbles.isEmpty());
        QCOMPARE(s.queue.pendingScrobbleCount(), 3);

        QSignalSpy submitted(&s.queue, &WriteQueue::scrobbleSubmitted);
        s.goOnlineAndFlush();
        QVERIFY(s.waitForRows(0));
        QCOMPARE(s.f.server.scrobbles.size(), 3);
        QCOMPARE(s.f.server.scrobbles.at(0).playedAtMs, 1000);
        QCOMPARE(s.f.server.scrobbles.at(1).songId, kOtherSong);
        QCOMPARE(s.f.server.scrobbles.at(1).playedAtMs, 2000);
        QCOMPARE(s.f.server.scrobbles.at(2).playedAtMs, 3000);
        QCOMPARE(submitted.count(), 3);
    }

    void aConnectionFailureQueuesAnOnlineScrobbleAndTheRetryTimerSendsIt()
    {
        Setup s;
        s.f.server.http().stop();
        ApiResult<Nothing> result{ApiError{}};
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 4242, &s.f.probe, done); }, &result));
        QVERIFY(result.ok());
        QVERIFY(s.waitForRows(1));
        QVERIFY(s.f.server.http().start());
        // The queue sends by itself after its retry delay.
        QVERIFY(s.waitForRows(0));
        QCOMPARE(s.f.server.scrobbles.size(), 1);
        QCOMPARE(s.f.server.scrobbles.first().playedAtMs, 4242);
    }

    void aConnectionFailureKeepsTheRowsAndStopsAtTheFirst()
    {
        Setup s;
        s.goOffline();
        for (int i = 0; i < 3; ++i) {
            QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 100 + i, &s.f.probe, done); }));
        }
        QVERIFY(s.waitForRows(3));
        s.f.server.http().stop();
        s.mode.setProbeIntervalMs(60'000);
        s.queue.setTimings(60'000, 1);
        // The mode is online again for the test, so the queue sends. The server is down, so the first request fails.
        s.mode.setManualOffline(false);
        s.f.server.http().start();
        QVERIFY(waitFor([&]() { return !s.mode.isOffline(); }));
        s.f.server.http().stop();
        QSignalSpy finished(&s.queue, &WriteQueue::flushFinished);
        s.queue.flush();
        QVERIFY(waitFor([&]() { return finished.count() == 1; }));
        QCOMPARE(s.rows(), 3);
        const QList<WriteRow> rows = s.f.read<QList<WriteRow>>(allRows);
        QCOMPARE(rows.first().lastError, QStringLiteral("network"));
        QCOMPARE(rows.first().attempts, 0);
    }

    void theServerSaysThatTheSongIsNotThereAndTheRowGoes()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(QStringLiteral("gone"), 1, &s.f.probe, done); }));
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 2, &s.f.probe, done); }));
        QSignalSpy dropped(&s.queue, &WriteQueue::rowDropped);
        s.goOnlineAndFlush();
        QVERIFY(s.waitForRows(0));
        QCOMPARE(dropped.count(), 1);
        // The next row still went out.
        QCOMPARE(s.f.server.scrobbles.size(), 1);
        QCOMPARE(s.f.server.scrobbles.first().songId, kSong);
    }

    void otherRefusalsOfTheServerGetAFewTriesAndThenTheRowGoes()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 7, &s.f.probe, done); }));
        s.f.server.failingEndpoint = QStringLiteral("scrobble");
        s.goOnlineAndFlush();
        for (int attempt = 1; attempt < WriteQueue::kMaxAttempts; ++attempt) {
            QSignalSpy finished(&s.queue, &WriteQueue::flushFinished);
            QVERIFY(waitFor([&]() { return !s.queue.isFlushing(); }));
            QCOMPARE(s.rows(), 1);
            QCOMPARE(s.f.read<QList<WriteRow>>(allRows).first().attempts, attempt);
            s.queue.flush();
        }
        QVERIFY(s.waitForRows(0));
        QVERIFY(s.f.server.scrobbles.isEmpty());
    }

    void starsAndRatingsMadeOfflineChangeTheCacheAtOnceAndGoOutLater()
    {
        Setup s;
        s.goOffline();
        QString previousStar = QStringLiteral("unset");
        int previousRating = -1;
        std::optional<ApiResult<Nothing>> starResult;
        std::optional<ApiResult<Nothing>> ratingResult;
        s.queue.setStarred(ItemKind::Song, kSong, true, QStringLiteral("2026-11-01T00:00:00Z"), &s.f.probe, [&](QString previous, ApiResult<Nothing> result) {
            previousStar = previous;
            starResult = std::move(result);
        });
        s.queue.setRating(kOtherSong, 4, &s.f.probe, [&](int previous, ApiResult<Nothing> result) {
            previousRating = previous;
            ratingResult = std::move(result);
        });
        QVERIFY(waitFor([&]() { return starResult && ratingResult; }));
        QVERIFY(starResult->ok());
        QVERIFY(ratingResult->ok());
        QCOMPARE(previousStar, QString());
        QCOMPARE(previousRating, 0);
        // The cache has the new values, and the queue holds both writes.
        QCOMPARE(s.f.read<QString>([](LibraryStore &store) { return store.starredAt(ItemKind::Song, kSong); }), QStringLiteral("2026-11-01T00:00:00Z"));
        QCOMPARE(s.f.read<int>([](LibraryStore &store) { return store.songRating(kOtherSong); }), 4);
        QVERIFY(s.waitForRows(2));
        s.f.server.starredIds.remove(kSong);

        s.goOnlineAndFlush();
        QVERIFY(s.waitForRows(0));
        QVERIFY(s.f.server.starredIds.contains(kSong));
        QCOMPARE(s.f.server.ratings.value(kOtherSong), 4);
    }

    void aRefusedStarGivesTheEarlierValueBackToTheCaller()
    {
        Setup s;
        std::optional<ApiResult<Nothing>> result;
        QString previous = QStringLiteral("unset");
        s.f.server.failingEndpoint = QStringLiteral("star");
        s.queue.setStarred(ItemKind::Song, kSong, true, QStringLiteral("x"), &s.f.probe, [&](QString before, ApiResult<Nothing> answer) {
            previous = before;
            result = std::move(answer);
        });
        QVERIFY(waitFor([&]() { return result.has_value(); }));
        QVERIFY(!result->ok());
        QCOMPARE(previous, QString());
        QCOMPARE(s.rows(), 0);
    }

    void rapidRatingsOfOneSongSendTheFirstAndTheLastValueOnly()
    {
        Setup s;
        s.f.server.latencyMs = 100;
        QList<int> answers;
        for (int rating = 1; rating <= 4; ++rating) {
            s.queue.setRating(kSong, rating, &s.f.probe, [&answers](int, ApiResult<Nothing> result) {
                answers.append(result.ok() ? 1 : 0);
            });
        }
        QVERIFY(waitFor([&]() { return answers.size() == 4; }));
        QCOMPARE(answers, (QList<int>{1, 1, 1, 1}));
        QCOMPARE(s.f.server.annotationCalls, (QStringList{QStringLiteral("setRating %1 1").arg(kSong), QStringLiteral("setRating %1 4").arg(kSong)}));
        QCOMPARE(s.f.server.ratings.value(kSong), 4);
        QCOMPARE(s.rows(), 0);
    }

    void aConnectionFailureKeepsOnlyTheNewestChangeInTheQueue()
    {
        Setup s;
        s.f.server.http().stop();
        QList<int> answers;
        for (int rating = 1; rating <= 3; ++rating) {
            s.queue.setRating(kSong, rating, &s.f.probe, [&answers](int, ApiResult<Nothing> result) {
                answers.append(result.ok() ? 1 : 0);
            });
        }
        QVERIFY(waitFor([&]() { return answers.size() == 3; }));
        QVERIFY(s.waitForRows(1));
        const QList<WriteRow> rows = s.f.read<QList<WriteRow>>(allRows);
        QCOMPARE(rows.first().payload.value(QStringLiteral("rating")).toInt(), 3);
        // Failed calls can switch the application to offline mode by itself. The test leaves that mode and sends the queue.
        QVERIFY(s.f.server.http().start());
        QVERIFY(waitFor([&]() {
            s.mode.goOnline();
            s.queue.flush();
            return s.queue.pendingCount() == 0 && s.rows() == 0;
        }));
        QCOMPARE(s.f.server.ratings.value(kSong), 3);
        QCOMPARE(s.f.server.annotationCalls, (QStringList{QStringLiteral("setRating %1 3").arg(kSong)}));
    }

    void aScrobbleThatWasInFlightAtAnEarlierRunIsNotSentAgain()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 1000, &s.f.probe, done); }));
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kOtherSong, 2000, &s.f.probe, done); }));
        QVERIFY(s.waitForRows(2));
        // The earlier run marked the first play as "sending" and stopped before the answer came.
        const qint64 firstId = s.f.read<QList<WriteRow>>(allRows).first().id;
        QVERIFY(s.f.read<bool>([firstId](LibraryStore &store) { return WriteQueueStore(store).markSending(firstId, kNow); }));

        // The next run has a new queue on the same cache. It cannot know if the server took the first play. A play that is missing is better
        // than a play that counts twice, so the new queue drops it and sends the other one.
        WriteQueue next(&s.f.library, s.f.client.get(), &s.mode);
        next.setTimings(30, 1);
        QSignalSpy dropped(&next, &WriteQueue::scrobblesDropped);
        s.mode.goOnline();
        QVERIFY(waitFor([&]() { return !s.mode.isOffline(); }));
        next.flush();
        QVERIFY(waitFor([&]() { return next.pendingCount() == 0 && s.rows() == 0; }));
        QCOMPARE(dropped.count(), 1);
        QCOMPARE(dropped.first().first().toInt(), 1);
        QCOMPARE(s.f.server.scrobbles.size(), 1);
        QCOMPARE(s.f.server.scrobbles.first().songId, kOtherSong);
        QCOMPARE(s.f.server.scrobbles.first().playedAtMs, 2000);
    }

    void aScrobbleThatGotAnAnswerOfFailureIsSentAgain()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 1000, &s.f.probe, done); }));
        QVERIFY(s.waitForRows(1));
        const qint64 id = s.f.read<QList<WriteRow>>(allRows).first().id;
        // The answer of a failure says that the server did not take the play. The mark goes away, so the play is safe to send again.
        QVERIFY(s.f.read<bool>([id](LibraryStore &store) {
            WriteQueueStore queue(store);
            return queue.markSending(id, kNow) && queue.recordFailure(id, QStringLiteral("network"), false);
        }));
        WriteQueue next(&s.f.library, s.f.client.get(), &s.mode);
        s.mode.goOnline();
        QVERIFY(waitFor([&]() { return !s.mode.isOffline(); }));
        next.flush();
        QVERIFY(waitFor([&]() { return next.pendingCount() == 0 && s.rows() == 0; }));
        QCOMPARE(s.f.server.scrobbles.size(), 1);
        QCOMPARE(s.f.server.scrobbles.first().playedAtMs, 1000);
    }

    void aScrobbleRowHasTheMarkWhileTheCallIsInFlight()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.scrobble(kSong, 1000, &s.f.probe, done); }));
        QVERIFY(s.waitForRows(1));
        s.f.server.latencyMs = 300;
        s.mode.goOnline();
        QVERIFY(waitFor([&]() { return !s.mode.isOffline(); }));
        s.queue.flush();
        QVERIFY(waitFor([&]() { return s.queue.scrobblesInFlight() == 1; }));
        QVERIFY(waitFor([&]() { return !s.f.read<QList<WriteRow>>(allRows).isEmpty() && s.f.read<QList<WriteRow>>(allRows).first().sendingSince > 0; }));
        QVERIFY(waitFor([&]() { return s.queue.scrobblesInFlight() == 0 && s.rows() == 0; }));
        QCOMPARE(s.f.server.scrobbles.size(), 1);
    }

    void theLastPlayQueueIsTheOnlyOneThatIsKept()
    {
        Setup s;
        s.goOffline();
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.savePlayQueue({kSong}, 0, 10, &s.f.probe, done); }));
        QVERIFY(call(s, [&](WriteQueue::Done done) { s.queue.savePlayQueue({kSong, kOtherSong}, 1, 2500, &s.f.probe, done); }));
        QVERIFY(s.waitForRows(1));
        s.goOnlineAndFlush();
        QVERIFY(s.waitForRows(0));
        QCOMPARE(s.f.server.playQueueSaves, 1);
        QCOMPARE(s.f.server.playQueue.ids, (QStringList{kSong, kOtherSong}));
        QCOMPARE(s.f.server.playQueue.current, 1);
        QCOMPARE(s.f.server.playQueue.position, 2500);
    }

    void theRulesOfTheCollapse()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        WriteQueueStore store(library);
        // A star and an unstar of one item: the last choice stays.
        QVERIFY(store.addStar(ItemKind::Song, kSong, true, kNow));
        QVERIFY(store.addStar(ItemKind::Song, kSong, false, kNow + 1));
        QVERIFY(store.addStar(ItemKind::Album, kSong, true, kNow + 2)); // another kind of item, the same id text
        QList<WriteRow> rows = allRows(library);
        QCOMPARE(rows.size(), 2);
        QCOMPARE(rows.at(0).kind, WriteKind::Unstar);
        QCOMPARE(rows.at(1).kind, WriteKind::Star);

        // The last rating of a song wins. Other songs keep theirs.
        QVERIFY(store.addRating(kSong, 2, kNow));
        QVERIFY(store.addRating(kOtherSong, 5, kNow));
        QVERIFY(store.addRating(kSong, 3, kNow));
        int ratingRows = 0;
        for (const WriteRow &row : allRows(library)) {
            if (row.kind == WriteKind::Rating) {
                ++ratingRows;
                if (row.payload.value(QStringLiteral("song")).toString() == kSong) {
                    QCOMPARE(row.payload.value(QStringLiteral("rating")).toInt(), 3);
                }
            }
        }
        QCOMPARE(ratingRows, 2);

        // The same play twice is one play. Another time is another play.
        QVERIFY(store.addScrobble(kSong, 100, kNow));
        QVERIFY(store.addScrobble(kSong, 100, kNow));
        QVERIFY(store.addScrobble(kSong, 200, kNow));
        QCOMPARE(store.counts().scrobbles, 2);

        // Only the last play queue stays.
        QVERIFY(store.addPlayQueue({kSong}, 0, 1, kNow));
        QVERIFY(store.addPlayQueue({kOtherSong}, 0, 2, kNow));
        int queueRows = 0;
        for (const WriteRow &row : allRows(library)) {
            if (row.kind == WriteKind::PlayQueue) {
                ++queueRows;
                QCOMPARE(row.payload.value(QStringLiteral("position")).toInt(), 2);
            }
        }
        QCOMPARE(queueRows, 1);
    }

    void theLimitsDropOldRowsAndTheOldestScrobblesFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        WriteQueueStore store(library);
        QVERIFY(store.addStar(ItemKind::Song, kSong, true, kNow));
        for (int i = 0; i < 10; ++i) {
            QVERIFY(store.addScrobble(kSong, i, kNow));
        }
        QCOMPARE(store.prune(kNow, WriteQueueStore::kMaxAgeMs, 4), 7);
        const QList<WriteRow> rows = allRows(library);
        QCOMPARE(rows.size(), 4);
        QCOMPARE(rows.at(0).kind, WriteKind::Star);
        QCOMPARE(rows.at(1).payload.value(QStringLiteral("time")).toInt(), 7);
        // The age limit.
        QCOMPARE(store.prune(kNow + WriteQueueStore::kMaxAgeMs + 1), 4);
        QCOMPARE(store.counts().total, 0);
    }

    void theRowsSurviveARestart()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore library;
            QVERIFY(library.open(path));
            WriteQueueStore store(library);
            QVERIFY(store.addScrobble(kSong, 55, kNow));
            QVERIFY(store.addStar(ItemKind::Song, kOtherSong, true, kNow));
            QVERIFY(store.recordFailure(1, QStringLiteral("network"), false));
        }
        LibraryStore library;
        QVERIFY(library.open(path));
        const QList<WriteRow> rows = allRows(library);
        QCOMPARE(rows.size(), 2);
        QCOMPARE(rows.at(0).payload.value(QStringLiteral("time")).toInt(), 55);
        QCOMPARE(rows.at(0).lastError, QStringLiteral("network"));
        QCOMPARE(rows.at(1).kind, WriteKind::Star);
    }

    void aWriteInAChangeThatFailsLeavesNothingBehind()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        WriteQueueStore store(library);
        QVERIFY(!WriteQueueStore::atomically(library, [&]() {
            return store.addScrobble(kSong, 1, kNow) && false;
        }));
        QCOMPARE(store.counts().total, 0);
    }
};

QTEST_MAIN(TestWriteQueue)
#include "tst_writequeue.moc"
