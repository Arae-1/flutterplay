// SPDX-License-Identifier: GPL-3.0-or-later
// The tests use a fake Discord on local sockets in a temporary folder. No real Discord is needed.
#include "core/discord/discordclient.h"
#include "core/discord/autotests/fakediscord.h"

#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;
using State = DiscordClient::State;

namespace
{
const QString kId = QStringLiteral("700000000000000001");

Activity activity(const QString &details)
{
    Activity result;
    result.details = details;
    result.largeImage = QStringLiteral("araeplay");
    return result;
}

QString detailsOf(const QJsonObject &command)
{
    return FakeDiscord::activityOf(command).value(QLatin1String("details")).toString();
}
} // namespace

class TestDiscordClient : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;
    std::unique_ptr<DiscordClient> m_client;

    void setUpClient(const QStringList &directories)
    {
        m_client = std::make_unique<DiscordClient>();
        m_client->setSocketDirectories(directories);
        m_client->setRetryDelaysMs({60});
        m_client->setHandshakeTimeoutMs(300);
    }

private Q_SLOTS:
    void init()
    {
        QVERIFY(m_dir.isValid());
        setUpClient({m_dir.path()});
    }

    void cleanup()
    {
        m_client.reset();
    }

    void discordNotRunningIsQuiet()
    {
        m_client->start(kId);
        QCOMPARE(m_client->state(), State::NotFound);
        QTest::qWait(250); // Several retries. Nothing shall break.
        QCOMPARE(m_client->state(), State::NotFound);
        m_client->setActivity(activity(QStringLiteral("Song"))); // Kept for later, no effect now.
        QCOMPARE(m_client->state(), State::NotFound);
    }

    void handshakeHasVersionAndId()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        QCOMPARE(server.handshakes().size(), 1);
        QCOMPARE(server.handshakes().first().value(QLatin1String("v")).toInt(), 1);
        QCOMPARE(server.handshakes().first().value(QLatin1String("client_id")).toString(), kId);
        QCOMPARE(server.frames().first().op, DiscordIpc::Op::Handshake);
    }

    void connectsWhenDiscordStartsLater()
    {
        m_client->start(kId);
        QCOMPARE(m_client->state(), State::NotFound);
        QTest::qWait(100);
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        QTRY_COMPARE(m_client->state(), State::Connected);
        QCOMPARE(server.connectionCount(), 1);
    }

    void dropsAndReconnectsAndSendsTheActivityAgain()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("Song")));
        QTRY_COMPARE(server.commands().size(), 1);
        server.dropClients();
        QTRY_COMPARE(server.connectionCount(), 2);
        QTRY_COMPARE(m_client->state(), State::Connected);
        // A new connection starts with no activity, so the client sends it again.
        QTRY_COMPARE(server.commands().size(), 2);
        QCOMPARE(detailsOf(server.commands().last()), QStringLiteral("Song"));
    }

    void discordThatClosesForGoodKeepsTheClientSearching()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        server.shutDown();
        QTRY_COMPARE(m_client->state(), State::NotFound);
        QTest::qWait(200);
        QCOMPARE(m_client->state(), State::NotFound);
    }

    void invalidIdIsRejected()
    {
        FakeDiscord server(m_dir.path());
        server.mode = FakeDiscord::Mode::Reject;
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Rejected);
    }

    void silentDiscordTimesOut()
    {
        FakeDiscord server(m_dir.path());
        server.mode = FakeDiscord::Mode::Silent;
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::NotFound);
        QVERIFY(server.connectionCount() >= 1);
    }

    void staleSocketFileIsSkipped()
    {
        // discord-ipc-0 is a plain file (a stale socket). The live socket is discord-ipc-1.
        QFile stale(m_dir.filePath(QStringLiteral("discord-ipc-0")));
        QVERIFY(stale.open(QIODevice::WriteOnly));
        stale.close();
        FakeDiscord server(m_dir.path(), 1);
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
    }

    void searchesTheFolderOfASandbox()
    {
        QTemporaryDir sandbox;
        QVERIFY(sandbox.isValid());
        QVERIFY(QDir(sandbox.path()).mkpath(QStringLiteral("app/com.discordapp.Discord")));
        FakeDiscord server(sandbox.filePath(QStringLiteral("app/com.discordapp.Discord")));
        QVERIFY(server.listen());
        setUpClient({m_dir.path(), sandbox.path(), sandbox.filePath(QStringLiteral("app/com.discordapp.Discord"))});
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
    }

    void defaultFoldersFollowTheOrderOfDiscord()
    {
        qputenv("XDG_RUNTIME_DIR", "/run/user/4242");
        qputenv("TMPDIR", "/var/tmp/x");
        const QStringList directories = DiscordClient::defaultSocketDirectories();
        QVERIFY(directories.size() >= 5);
        QCOMPARE(directories.at(0), QStringLiteral("/run/user/4242"));
        QCOMPARE(directories.at(1), QStringLiteral("/run/user/4242/app/com.discordapp.Discord"));
        QCOMPARE(directories.at(2), QStringLiteral("/run/user/4242/snap.discord"));
        QCOMPARE(directories.at(3), QStringLiteral("/var/tmp/x"));
        QCOMPARE(directories.last(), QStringLiteral("/tmp"));
        qunsetenv("XDG_RUNTIME_DIR");
        qunsetenv("TMPDIR");
    }

    void activityGoesOutOnceAndTheSameActivityIsNotSentAgain()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        m_client->setActivity(activity(QStringLiteral("One")));
        QTRY_COMPARE(server.commands().size(), 1);
        m_client->setActivity(activity(QStringLiteral("One")));
        QTest::qWait(100);
        QCOMPARE(server.commands().size(), 1);
        m_client->setActivity(activity(QStringLiteral("Two")));
        QTRY_COMPARE(server.commands().size(), 2);
        const QJsonObject args = server.commands().first().value(QLatin1String("args")).toObject();
        QVERIFY(args.value(QLatin1String("pid")).toInteger() > 0);
        QCOMPARE(server.commands().first().value(QLatin1String("cmd")).toString(), QStringLiteral("SET_ACTIVITY"));
        QVERIFY(!server.commands().first().value(QLatin1String("nonce")).toString().isEmpty());
    }

    void activityFromBeforeTheConnectionGoesOutOnReady()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        server.mode = FakeDiscord::Mode::Silent;
        m_client->setHandshakeTimeoutMs(5000);
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("Early")));
        QTRY_COMPARE(server.frames().size(), 1); // The handshake is here.
        QCOMPARE(m_client->state(), State::Connecting);
        QVERIFY(server.commands().isEmpty());
        server.sendToClients(DiscordIpc::Op::Frame, R"({"cmd":"DISPATCH","data":{"v":1},"evt":"READY"})");
        QTRY_COMPARE(m_client->state(), State::Connected);
        QTRY_COMPARE(server.commands().size(), 1);
        QCOMPARE(detailsOf(server.commands().first()), QStringLiteral("Early"));
    }

    void burstOfUpdatesStaysInsideTheRateLimitAndTheLastOneWins()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->setRateLimit(2, 400);
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        for (int i = 0; i < 20; ++i) {
            m_client->setActivity(activity(QStringLiteral("Seek %1").arg(i)));
        }
        QTRY_COMPARE_WITH_TIMEOUT(server.commands().size(), 2, 1000);
        // Inside the window of 400 ms the client sent no third message.
        QTest::qWait(150);
        QCOMPARE(server.commands().size(), 2);
        // After the window the newest activity goes out, and nothing in between.
        QTRY_COMPARE_WITH_TIMEOUT(server.commands().size(), 3, 1500);
        QCOMPARE(detailsOf(server.commands().last()), QStringLiteral("Seek 19"));
        QTest::qWait(500);
        QCOMPARE(server.commands().size(), 3);
    }

    void defaultRateLimitIsFiveInTwentySeconds()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        for (int i = 0; i < 12; ++i) {
            m_client->setActivity(activity(QStringLiteral("Song %1").arg(i)));
            QTest::qWait(20);
        }
        QTest::qWait(100);
        QCOMPARE(server.commands().size(), 5);
    }

    void stopClearsTheActivityAndClosesTheConnection()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("Song")));
        QTRY_COMPARE(server.commands().size(), 1);
        m_client->stop();
        QCOMPARE(m_client->state(), State::Stopped);
        QTRY_COMPARE(server.commands().size(), 2);
        QVERIFY(FakeDiscord::isClear(server.commands().last()));
        QTest::qWait(200);
        QCOMPARE(server.connectionCount(), 1); // No new attempt after the stop.
    }

    void stopClearsAlsoInsideTheRateLimit()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->setRateLimit(1, 60'000);
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("Song")));
        QTRY_COMPARE(server.commands().size(), 1);
        m_client->setActivity(activity(QStringLiteral("Other")));
        m_client->stop();
        QTRY_COMPARE(server.commands().size(), 2);
        QVERIFY(FakeDiscord::isClear(server.commands().last()));
    }

    void stopWithNothingShownSendsNothing()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        m_client->stop();
        QTest::qWait(100);
        QVERIFY(server.commands().isEmpty());
    }

    void clearingTheActivityAfterASongSendsTheClear()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("Song")));
        QTRY_COMPARE(server.commands().size(), 1);
        m_client->setActivity(std::nullopt);
        QTRY_COMPARE(server.commands().size(), 2);
        QVERIFY(FakeDiscord::isClear(server.commands().last()));
        m_client->setActivity(std::nullopt);
        QTest::qWait(100);
        QCOMPARE(server.commands().size(), 2);
    }

    void stoppedClientNeverConnects()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->setActivity(activity(QStringLiteral("Song")));
        QTest::qWait(200);
        QCOMPARE(m_client->state(), State::Stopped);
        QCOMPARE(server.connectionCount(), 0);
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        m_client->stop();
        const int seen = server.connectionCount();
        QTest::qWait(200);
        QCOMPARE(server.connectionCount(), seen);
    }

    void anotherIdRestartsTheConnection()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        m_client->start(kId); // The same ID: no new connection.
        QCOMPARE(server.connectionCount(), 1);
        m_client->start(QStringLiteral("700000000000000002"));
        QTRY_COMPARE(server.handshakes().size(), 2);
        QCOMPARE(server.handshakes().last().value(QLatin1String("client_id")).toString(), QStringLiteral("700000000000000002"));
        QTRY_COMPARE(m_client->state(), State::Connected);
    }

    void pingIsAnsweredWithPongAndTheSamePayload()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        server.sendToClients(DiscordIpc::Op::Ping, QByteArray("12345"));
        QTRY_COMPARE(server.countOf(DiscordIpc::Op::Pong), 1);
        for (const DiscordIpc::Frame &frame : server.frames()) {
            if (frame.op == DiscordIpc::Op::Pong) {
                QCOMPARE(frame.payload, QByteArray("12345"));
            }
        }
    }

    void errorAnswerKeepsTheConnection()
    {
        FakeDiscord server(m_dir.path());
        server.answerCommandsWithError = true;
        QVERIFY(server.listen());
        m_client->start(kId);
        m_client->setActivity(activity(QStringLiteral("One")));
        QTRY_COMPARE(server.commands().size(), 1);
        QTest::qWait(100);
        QCOMPARE(m_client->state(), State::Connected);
        m_client->setActivity(activity(QStringLiteral("Two")));
        QTRY_COMPARE(server.commands().size(), 2);
        QCOMPARE(server.connectionCount(), 1);
    }

    void badFrameDropsTheConnectionAndTheClientComesBack()
    {
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        m_client->start(kId);
        QTRY_COMPARE(m_client->state(), State::Connected);
        server.sendRaw(QByteArray::fromHex("0900000000000000"));
        QTRY_COMPARE(server.connectionCount(), 2);
        QTRY_COMPARE(m_client->state(), State::Connected);
    }

    void frameInPiecesIsAccepted()
    {
        FakeDiscord server(m_dir.path());
        server.mode = FakeDiscord::Mode::Silent;
        QVERIFY(server.listen());
        m_client->setHandshakeTimeoutMs(5000);
        m_client->start(kId);
        QTRY_COMPARE(server.connectionCount(), 1);
        QTRY_COMPARE(server.frames().size(), 1);
        const QByteArray ready = DiscordIpc::encodeFrame(DiscordIpc::Op::Frame, R"({"cmd":"DISPATCH","data":{"v":1},"evt":"READY"})");
        server.sendRaw(ready.left(5));
        QTest::qWait(50);
        QCOMPARE(m_client->state(), State::Connecting);
        server.sendRaw(ready.mid(5, 20));
        QTest::qWait(50);
        QCOMPARE(m_client->state(), State::Connecting);
        server.sendRaw(ready.mid(25));
        QTRY_COMPARE(m_client->state(), State::Connected);
    }

    void retryDelayGrowsAndStaysAtTheLastValue()
    {
        m_client->setRetryDelaysMs({40, 80});
        m_client->start(kId);
        QTest::qWait(400);
        QCOMPARE(m_client->state(), State::NotFound);
        FakeDiscord server(m_dir.path());
        QVERIFY(server.listen());
        QTRY_COMPARE_WITH_TIMEOUT(m_client->state(), State::Connected, 1000);
    }
};

QTEST_MAIN(TestDiscordClient)
#include "tst_discordclient.moc"
