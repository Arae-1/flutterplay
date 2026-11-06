// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <optional>

using namespace Araeplay;
using namespace Araeplay::Testing;

/// A wallet that never answers, like a wallet that waits for the user to unlock it.
class SilentCredentialStore : public CredentialStore
{
public:
    void readPassword(const QString &, QObject *, Callback) override
    {
    }
    void writePassword(const QString &, const QString &, QObject *, Callback) override
    {
    }
    void deletePassword(const QString &, QObject *, Callback) override
    {
    }
};

class TestSession : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    MemoryCredentialStore m_credentials;

    std::unique_ptr<Session> makeSession()
    {
        return std::make_unique<Session>(m_data.path(), m_cache.path(), &m_credentials);
    }

    static int songCount(Session &session)
    {
        std::optional<int> count;
        session.library()->run<int>(
            [](LibraryStore &store) {
                LibraryQuery q;
                q.entity = LibraryEntity::Song;
                return store.count(q);
            },
            &session,
            [&count](int value) {
                count = value;
            });
        QElapsedTimer timer;
        timer.start();
        while (!count && timer.elapsed() < 10'000) {
            QTest::qWait(2);
        }
        return count.value_or(-1);
    }

    /// Connect and confirm the question about plain HTTP, which the servers of the tests need.
    static void connectConfirmed(Session &session, const QString &url, const QString &userName, const QString &password)
    {
        session.connectToServer(QString(), url, userName, password);
        session.confirmPlainHttp();
    }

    static void waitForReadyAndSync(Session &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
        m_credentials.failure.clear();
    }

    void withoutProfileTheSetupIsNeeded()
    {
        auto session = makeSession();
        session->start();
        QCOMPARE(session->state(), Session::NoServer);
        QVERIFY(session->errorMessage().isEmpty());
        QVERIFY(session->library() == nullptr);
    }

    void withoutProfileTheStateStaysNoServerWhileTheWalletIsSilent()
    {
        // The setup form must show at first start even when the wallet never answers.
        SilentCredentialStore wallet;
        Session session(m_data.path(), m_cache.path(), &wallet);
        QSignalSpy spy(&session, &Session::stateChanged);
        session.start();
        QTest::qWait(50);
        QCOMPARE(session.state(), Session::NoServer);
        QCOMPARE(spy.count(), 0);
        QVERIFY(session.library() == nullptr);
    }

    void profileWithASilentWalletNeverShowsTheLibrary()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        SilentCredentialStore wallet;
        Session session(m_data.path(), m_cache.path(), &wallet);
        session.start();
        QTest::qWait(100);
        // The state shows that the program waits for the wallet. The library is not reachable.
        QCOMPARE(session.state(), Session::Connecting);
        QVERIFY(session.library() == nullptr);
    }

    void unusableDataFolderShowsAnErrorAndNoLibrary()
    {
        QVERIFY(QDir().mkpath(m_data.path()));
        QFile blocker(m_data.filePath(QStringLiteral("blocker")));
        QVERIFY(blocker.open(QIODevice::WriteOnly));
        blocker.close();
        // A file in place of the data folder: the database cannot be opened.
        Session session(blocker.fileName(), m_cache.path(), &m_credentials);
        session.start();
        QCOMPARE(session.state(), Session::NoServer);
        QVERIFY(!session.errorMessage().isEmpty());
        QVERIFY(session.library() == nullptr);
    }

    void nameIsSavedAndShown()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            session->connectToServer(QStringLiteral("  Home server "), server.url().toString(), server.user, server.password);
            session->confirmPlainHttp();
            waitForReadyAndSync(*session);
            QCOMPARE(session->serverName(), QStringLiteral("Home server"));
            QCOMPARE(session->profileName(), QStringLiteral("Home server"));
        }
        auto session = makeSession();
        session->start();
        QCOMPARE(session->serverName(), QStringLiteral("Home server"));
        QCOMPARE(session->serverUrl(), server.url().toString());
        waitForReadyAndSync(*session);
    }

    void emptyNameShowsTheHost()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        QVERIFY(session->profileName().isEmpty());
        QCOMPARE(session->serverName(), server.url().host());
    }

    void connectAgainWithAnotherNameRenamesTheProfile()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        session->connectToServer(QStringLiteral("First"), server.url().toString(), server.user, server.password);
        session->confirmPlainHttp();
        waitForReadyAndSync(*session);

        session->signInAgain();
        QCOMPARE(session->profileName(), QStringLiteral("First"));
        session->connectToServer(QStringLiteral("Second"), server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        QCOMPARE(session->serverName(), QStringLiteral("Second"));
        QCOMPARE(m_credentials.passwords.size(), 1);

        auto restarted = makeSession();
        restarted->start();
        QCOMPARE(restarted->serverName(), QStringLiteral("Second"));
        waitForReadyAndSync(*restarted);
    }

    void successfulConnectSavesProfileAndPasswordAndSyncs()
    {
        FakeNavidrome server(3, 2, 5);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        QCOMPARE(session->state(), Session::Connecting);
        waitForReadyAndSync(*session);

        QVERIFY(session->errorMessage().isEmpty());
        QVERIFY(session->syncError().isEmpty());
        QCOMPARE(songCount(*session), 30);
        QCOMPARE(m_credentials.passwords.size(), 1);
        QCOMPARE(m_credentials.passwords.constBegin().value(), server.password);
        QVERIFY(session->coverArtCache() != nullptr);
        QVERIFY(session->usesPlainHttp());
    }

    void theTimeOfTheLastSyncIsKnownAfterASyncAndAfterARestart()
    {
        FakeNavidrome server(3, 2, 5);
        QVERIFY(server.start());
        QDateTime synced;
        {
            auto session = makeSession();
            session->start();
            QVERIFY(!session->lastSyncTime().isValid());
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
            QTRY_VERIFY_WITH_TIMEOUT(session->lastSyncTime().isValid(), 10'000);
            synced = session->lastSyncTime();
            QVERIFY(synced <= QDateTime::currentDateTimeUtc().addSecs(2));
            QVERIFY(synced >= QDateTime::currentDateTimeUtc().addSecs(-60));
        }
        // The next start reads the time from the cache.
        auto session = makeSession();
        session->start();
        QTRY_COMPARE_WITH_TIMEOUT(session->lastSyncTime().isValid() ? session->lastSyncTime().toSecsSinceEpoch() : 0, synced.toSecsSinceEpoch(), 10'000);
        waitForReadyAndSync(*session);
        // The new sync does not move the time back. It ends later than the first one, or in the same second.
        QTRY_VERIFY_WITH_TIMEOUT(session->lastSyncTime() >= synced, 10'000);
        // A server that goes away takes the time with it.
        session->forgetServer();
        QTRY_VERIFY_WITH_TIMEOUT(!session->lastSyncTime().isValid(), 10'000);
    }

    void addressWithoutSchemeUsesHttps()
    {
        auto session = makeSession();
        QVERIFY(!session->isPlainHttp(QStringLiteral("music.example.org")));
        QVERIFY(session->isPlainHttp(QStringLiteral("http://music.example.org")));
    }

    void wrongPasswordShowsAnErrorAndSavesNothing()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, QStringLiteral("wrong"));
        QTRY_COMPARE(session->state(), Session::NoServer);
        QVERIFY(!session->errorMessage().isEmpty());
        QVERIFY(m_credentials.passwords.isEmpty());

        auto second = makeSession();
        second->start();
        QCOMPARE(second->state(), Session::NoServer);
        QVERIFY(second->errorMessage().isEmpty());
    }

    void untrustedCertificateShowsAnError()
    {
        if (!QSslSocket::supportsSsl()) {
            QSKIP("This build of Qt has no TLS support.");
        }
        FakeNavidrome server(1, 1, 1, true);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(session->state(), Session::NoServer, 15'000);
        QVERIFY2(session->errorMessage().startsWith(QLatin1String("The certificate of the server is not trusted: ")), qPrintable(session->errorMessage()));
        QVERIFY2(!session->errorMessage().contains(QLatin1String("handshake")), qPrintable(session->errorMessage()));
        QVERIFY(!session->usesPlainHttp());
        QVERIFY(m_credentials.passwords.isEmpty());
    }

    void httpsToAPlainServerSuggestsHttp()
    {
        if (!QSslSocket::supportsSsl()) {
            QSKIP("This build of Qt has no TLS support.");
        }
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QUrl url = server.url();
        url.setScheme(QStringLiteral("https"));
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, url.toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(session->state(), Session::NoServer, 15'000);
        QCOMPARE(session->errorMessage(), QStringLiteral("The server does not answer with HTTPS. Try http:// instead."));
        QVERIFY(m_credentials.passwords.isEmpty());
    }

    void unreachableServerShowsAnError()
    {
        QUrl url;
        {
            FakeNavidrome server(1, 1, 1);
            QVERIFY(server.start());
            url = server.url();
        }
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, url.toString(), QStringLiteral("ann"), QStringLiteral("x"));
        QTRY_COMPARE(session->state(), Session::NoServer);
        QVERIFY(session->errorMessage().contains(QLatin1String("Cannot reach")));
    }

    void invalidInputGivesAnErrorWithoutARequest()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, QString(), QStringLiteral("ann"), QStringLiteral("x"));
        QVERIFY(!session->errorMessage().isEmpty());
        connectConfirmed(*session, server.url().toString(), QStringLiteral("ann"), QString());
        QVERIFY(!session->errorMessage().isEmpty());
        QCOMPARE(session->state(), Session::NoServer);
        QCOMPARE(server.http().requests().size(), 0);
    }

    void nextStartShowsTheCacheAndSyncsAgain()
    {
        FakeNavidrome server(3, 2, 5);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        auto session = makeSession();
        session->start();
        QCOMPARE(session->serverUrl(), server.url().toString());
        QCOMPARE(session->serverName(), server.url().host());
        QCOMPARE(session->userName(), server.user);
        waitForReadyAndSync(*session);
        QCOMPARE(songCount(*session), 30);
        QCOMPARE(m_credentials.passwords.size(), 1);
    }

    void missingPasswordAsksAgainWithTheFormFilled()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        m_credentials.passwords.clear();
        auto session = makeSession();
        session->start();
        QTRY_COMPARE(session->state(), Session::NoServer);
        QVERIFY(!session->errorMessage().isEmpty());
        QCOMPARE(session->userName(), server.user);
    }

    void walletFailureOnStartIsShown()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        m_credentials.failure = QStringLiteral("no wallet");
        auto session = makeSession();
        session->start();
        QTRY_COMPARE(session->state(), Session::NoServer);
        QVERIFY(session->errorMessage().contains(QLatin1String("no wallet")));
    }

    void walletFailureOnSaveKeepsTheSessionAndWarns()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        m_credentials.failure = QStringLiteral("no wallet");
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        QVERIFY(session->errorMessage().contains(QLatin1String("no wallet")));
        QVERIFY(m_credentials.passwords.isEmpty());
    }

    void syncFailureKeepsTheCache()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);

        server.failingEndpoint = QStringLiteral("getPlaylists");
        session->refresh();
        QTRY_VERIFY_WITH_TIMEOUT(!session->syncError().isEmpty(), 15'000);
        QCOMPARE(session->state(), Session::Ready);
        QCOMPARE(songCount(*session), 8);
        QVERIFY(!session->syncNeedsSignIn());
    }

    void changedPasswordOnTheServerAsksToSignIn()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        m_credentials.passwords[m_credentials.passwords.constBegin().key()] = QStringLiteral("old password");
        auto session = makeSession();
        session->start();
        QTRY_VERIFY_WITH_TIMEOUT(session->syncNeedsSignIn(), 15'000);
        QCOMPARE(session->state(), Session::Ready);

        session->signInAgain();
        QCOMPARE(session->state(), Session::NoServer);
        QCOMPARE(session->userName(), server.user);
    }

    void forgetServerDeletesEverything()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);

        session->forgetServer();
        QCOMPARE(session->state(), Session::NoServer);
        QTRY_VERIFY(m_credentials.passwords.isEmpty());
        QVERIFY(session->library() == nullptr);

        auto second = makeSession();
        second->start();
        QCOMPARE(second->state(), Session::NoServer);
        QVERIFY(second->serverUrl().isEmpty());
    }

    void sameServerAndUserKeepTheProfile()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        session->signInAgain();
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QVERIFY(!session->isAwaitingPlainHttpConfirmation());
        waitForReadyAndSync(*session);
        QCOMPARE(m_credentials.passwords.size(), 1);
    }

    void plainHttpWaitsForConfirmation()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        QSignalSpy spy(session.get(), &Session::plainHttpConfirmationChanged);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QVERIFY(session->isAwaitingPlainHttpConfirmation());
        QCOMPARE(spy.count(), 1);
        QCOMPARE(session->state(), Session::NoServer);
        QVERIFY(m_credentials.passwords.isEmpty());

        session->confirmPlainHttp();
        QVERIFY(!session->isAwaitingPlainHttpConfirmation());
        QCOMPARE(session->state(), Session::Connecting);
        waitForReadyAndSync(*session);
    }

    void cancelledPlainHttpDoesNotConnect()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        session->cancelPlainHttp();
        QVERIFY(!session->isAwaitingPlainHttpConfirmation());
        QCOMPARE(session->state(), Session::NoServer);
        QVERIFY(m_credentials.passwords.isEmpty());
        // A later confirm has nothing to do.
        session->confirmPlainHttp();
        QCOMPARE(session->state(), Session::NoServer);
    }

    void failedConnectDoesNotStoreTheConfirmation()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, QStringLiteral("wrong"));
        QTRY_COMPARE(session->state(), Session::NoServer);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QVERIFY(session->isAwaitingPlainHttpConfirmation());
    }

    void confirmationSurvivesRestartAndEndsWithAnotherAddress()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto session = makeSession();
            session->start();
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
        }
        auto session = makeSession();
        session->start();
        waitForReadyAndSync(*session);
        session->signInAgain();
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QVERIFY(!session->isAwaitingPlainHttpConfirmation());
        waitForReadyAndSync(*session);

        // Another address is another confirmation, also for the same host.
        session->signInAgain();
        const QString otherAddress = server.url().toString() + QLatin1String("/other");
        session->connectToServer(QString(), otherAddress, server.user, server.password);
        QVERIFY(session->isAwaitingPlainHttpConfirmation());
    }

    void encryptedAddressNeedsNoConfirmation()
    {
        auto session = makeSession();
        session->start();
        session->connectToServer(QString(), QStringLiteral("https://127.0.0.1:1"), QStringLiteral("ann"), QStringLiteral("x"));
        QVERIFY(!session->isAwaitingPlainHttpConfirmation());
    }
};

QTEST_MAIN(TestSession)
#include "tst_session.moc"
