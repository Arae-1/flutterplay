// SPDX-License-Identifier: GPL-3.0-or-later
// The queue sends to the fake server only. A test makes the server fail with the switch "offline" or with a failing endpoint.
#include "core/api/httptransport.h"
#include "core/scrobble/scrobblequeue.h"
#include "testing/fakenavidrome.h"

#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestScrobbleQueue : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 10'000;
    const QString m_profile = QStringLiteral("profile-1");
    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};

    std::unique_ptr<SubsonicClient> makeClient(const FakeNavidrome &server)
    {
        return std::make_unique<SubsonicClient>(ServerProfile{server.url(), server.user}, server.password, &m_transport);
    }

private Q_SLOTS:
    void aPlayGoesToTheServerAtOnce()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);

        QVERIFY(queue.enqueue(QStringLiteral("s0-0-1"), 1'700'000'000'500));
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 1, waitMs);
        QCOMPARE(submitted.first().at(0).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(server.scrobbles.size(), 1);
        QCOMPARE(server.scrobbles.first().songId, QStringLiteral("s0-0-1"));
        QCOMPARE(server.scrobbles.first().playedAtMs, qint64(1'700'000'000'500));
        QVERIFY(server.scrobbles.first().submission);
        QCOMPARE(queue.pendingCount(), 0);
        QVERIFY(!queue.isSending());
    }

    void playsAreSentInTheOrderOfTheStore()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);

        // The calls come faster than the server answers. The queue still sends one play at a time.
        for (int i = 0; i < 5; ++i) {
            QVERIFY(queue.enqueue(QStringLiteral("s0-0-%1").arg(i % 3), 1000 + i));
        }
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 5, waitMs);
        QCOMPARE(server.scrobbles.size(), 5);
        for (int i = 0; i < 5; ++i) {
            QCOMPARE(server.scrobbles.at(i).playedAtMs, qint64(1000 + i));
        }
        QCOMPARE(queue.pendingCount(), 0);
    }

    void anOfflineServerKeepsThePlaysAndTheyGoLaterInOrder()
    {
        FakeNavidrome server(1, 1, 3);
        server.offline = true;
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        queue.setRetryDelays(30, 120);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);

        QVERIFY(queue.enqueue(QStringLiteral("s0-0-0"), 1000));
        QVERIFY(queue.enqueue(QStringLiteral("s0-0-1"), 2000));
        // The queue tries again after a pause, and it keeps both plays.
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 4, waitMs);
        QCOMPARE(queue.pendingCount(), 2);
        QVERIFY(server.scrobbles.isEmpty());
        QCOMPARE(submitted.size(), 0);

        server.offline = false;
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 2, waitMs);
        QCOMPARE(queue.pendingCount(), 0);
        // Each play went once, and the older play went first.
        QCOMPARE(server.scrobbles.size(), 2);
        QCOMPARE(server.scrobbles.at(0).playedAtMs, qint64(1000));
        QCOMPARE(server.scrobbles.at(1).playedAtMs, qint64(2000));
        QVERIFY(!queue.isWaiting());
    }

    void theWaitBeforeTheNextTryGrowsAndHasALimit()
    {
        FakeNavidrome server(1, 1, 1);
        server.offline = true;
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        queue.setRetryDelays(40, 160);
        QVERIFY(queue.enqueue(QStringLiteral("s0-0-0"), 1));
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(queue.isWaiting(), waitMs);
        // Tries at about 0, 40, 120, 280, 440, 600 ms. A wait without growth would give twice as many in the same time.
        QTest::qWait(700);
        const int hits = server.hits(QStringLiteral("/rest/scrobble"));
        QVERIFY2(hits >= 4 && hits <= 8, qPrintable(QString::number(hits)));
    }

    void aServerErrorKeepsThePlay()
    {
        FakeNavidrome server(1, 1, 1);
        server.failingEndpoint = QStringLiteral("scrobble");
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        queue.setRetryDelays(30, 60);
        QSignalSpy discarded(&queue, &ScrobbleQueue::discarded);
        QVERIFY(queue.enqueue(QStringLiteral("s0-0-0"), 1));
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 3, waitMs);
        QCOMPARE(queue.pendingCount(), 1);
        QCOMPARE(discarded.size(), 0);
        server.failingEndpoint.clear();
        QTRY_COMPARE_WITH_TIMEOUT(queue.pendingCount(), 0, waitMs);
        QCOMPARE(server.scrobbles.size(), 1);
    }

    void aSongThatTheServerDoesNotKnowIsDiscardedAndTheNextPlayGoes()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QSignalSpy discarded(&queue, &ScrobbleQueue::discarded);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);
        QVERIFY(queue.enqueue(QStringLiteral("deleted-song"), 1));
        QVERIFY(queue.enqueue(QStringLiteral("s0-0-1"), 2));
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 1, waitMs);
        QCOMPARE(discarded.size(), 1);
        QCOMPARE(discarded.first().at(0).toString(), QStringLiteral("deleted-song"));
        QCOMPARE(queue.pendingCount(), 0);
        QCOMPARE(server.scrobbles.size(), 1);
        QCOMPARE(server.scrobbles.first().songId, QStringLiteral("s0-0-1"));
    }

    void thePlaysAreSentAtTheNextStart()
    {
        FakeNavidrome server(1, 1, 3);
        server.offline = true;
        QVERIFY(server.start());
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        auto client = makeClient(server);
        {
            // The first run cannot reach the server and ends.
            ScrobbleStore store;
            QVERIFY(store.open(path));
            ScrobbleQueue queue(&store, client.get(), m_profile);
            QVERIFY(queue.enqueue(QStringLiteral("s0-0-0"), 1000));
            QVERIFY(queue.enqueue(QStringLiteral("s0-0-2"), 2000));
            QTRY_VERIFY_WITH_TIMEOUT(queue.isWaiting(), waitMs);
        }
        QVERIFY(server.scrobbles.isEmpty());

        // The next run finds the plays in the file. A profile with another id does not send them.
        server.offline = false;
        ScrobbleStore store;
        QVERIFY(store.open(path));
        {
            ScrobbleQueue other(&store, client.get(), QStringLiteral("another-profile"));
            other.flush();
            QTest::qWait(150);
            QVERIFY(server.scrobbles.isEmpty());
        }
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QCOMPARE(queue.pendingCount(), 2);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);
        queue.flush();
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 2, waitMs);
        QCOMPARE(server.scrobbles.size(), 2);
        QCOMPARE(server.scrobbles.at(0).playedAtMs, qint64(1000));
        QCOMPARE(server.scrobbles.at(1).playedAtMs, qint64(2000));
    }

    void aPlayIsNeverSentTwice()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QSignalSpy submitted(&queue, &ScrobbleQueue::submitted);
        QVERIFY(queue.enqueue(QStringLiteral("s0-0-0"), 1));
        // Calls of flush() while the play is on its way, and after it, send nothing more.
        queue.flush();
        queue.flush();
        QTRY_COMPARE_WITH_TIMEOUT(submitted.size(), 1, waitMs);
        queue.flush();
        queue.flush();
        QTest::qWait(200);
        QCOMPARE(server.scrobbles.size(), 1);
        QCOMPARE(server.hits(QStringLiteral("/rest/scrobble")), 1);
    }

    void aStorageFailureStopsTheQueue()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        ScrobbleStore store; // Not open: every write fails.
        auto client = makeClient(server);
        ScrobbleQueue queue(&store, client.get(), m_profile);
        QSignalSpy failed(&queue, &ScrobbleQueue::storageFailed);
        QVERIFY(!queue.enqueue(QStringLiteral("s0-0-0"), 1));
        QCOMPARE(failed.size(), 1);
        QVERIFY(!queue.enqueue(QStringLiteral("s0-0-0"), 2));
        QCOMPARE(failed.size(), 1);
        QTest::qWait(100);
        QVERIFY(server.scrobbles.isEmpty());
    }
};

QTEST_MAIN(TestScrobbleQueue)
#include "tst_scrobblequeue.moc"
