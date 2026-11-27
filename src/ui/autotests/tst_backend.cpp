// SPDX-License-Identifier: GPL-3.0-or-later
// The port of tst_session to the Rust object Backend (crate flutterplay_desktop, src/backend.rs). The case names are the case names of tst_session.
// The core runs on the fake server (the same FakeNavidrome as flutterplay-fakeserver) and a wallet in memory. The test never uses the desktop wallet
// and never makes a request to a real server.
//
// DIFFERENCE FROM tst_session. The C++ class changed its properties in the same call. The Rust object shows the state that the core sends, so a
// property changes a little later: the test waits with QTRY for each change. A wait for a state that the object has already (for example
// NoServer after the start) does not prove an end, so the test waits for the text of the error or for the state that comes next.
// The cases have a few more waits than in tst_session. The checks of the cases are the same.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QSslSocket>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

::rust::Box<TestWallet> makeWallet()
{
    return new_test_wallet();
}

/// Forget the plain http confirmation: the test servers have no TLS.
void connectConfirmed(Backend &session, const QString &url, const QString &userName, const QString &password)
{
    session.connectToServer(QString(), url, userName, password);
    session.confirmPlainHttp();
}
} // namespace

class TestBackendRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = makeWallet();

    /// A new backend on a new core. The directories and the wallet are the ones of the test, so a second backend is a restart of the program.
    std::unique_ptr<Backend> makeSession(const TestWallet &wallet, const QString &dataPath = QString())
    {
        stop_test_app();
        const std::string data = (dataPath.isEmpty() ? m_data.path() : dataPath).toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), wallet);
        return std::make_unique<Backend>();
    }

    std::unique_ptr<Backend> makeSession()
    {
        return makeSession(*m_wallet);
    }

    static int songCount()
    {
        return test_song_count();
    }

    /// Wait until the backend is ready and its first sync has ended. The core sends the state "Ready" and the flag "syncing" in one state. The
    /// wait for the time of the last sync makes the end of the sync sure.
    static void waitForReadyAndSync(Backend &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.getSyncing() && session.getLastSyncTime().isValid(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        stop_test_app();
    }

    void withoutProfileTheSetupIsNeeded()
    {
        auto session = makeSession();
        session->start();
        QTest::qWait(200);
        QCOMPARE(session->getState(), State::NoServer);
        QVERIFY(session->getErrorMessage().isEmpty());
        QVERIFY(session->libraryOf() == nullptr);
    }

    void withoutProfileTheStateStaysNoServerWhileTheWalletIsSilent()
    {
        // The setup form must show at first start even when the wallet never answers.
        auto silent = makeWallet();
        silent->set_silent(true);
        auto session = makeSession(*silent);
        QSignalSpy spy(session.get(), &Backend::stateChanged);
        session->start();
        QTest::qWait(200);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(spy.count(), 0);
        QVERIFY(session->libraryOf() == nullptr);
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
        auto silent = makeWallet();
        silent->set_silent(true);
        auto session = makeSession(*silent);
        session->start();
        // The state shows that the program waits for the wallet. The library is not reachable.
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::Connecting, 5'000);
        QTest::qWait(200);
        QCOMPARE(session->getState(), State::Connecting);
        QVERIFY(session->libraryOf() == nullptr);
    }

    void unusableDataFolderShowsAnErrorAndNoLibrary()
    {
        QVERIFY(QDir().mkpath(m_data.path()));
        QFile blocker(m_data.filePath(QStringLiteral("blocker")));
        QVERIFY(blocker.open(QIODevice::WriteOnly));
        blocker.close();
        // A file in place of the data folder: the database cannot be opened.
        auto session = makeSession(*m_wallet, blocker.fileName());
        session->start();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 10'000);
        QCOMPARE(session->getState(), State::NoServer);
        QVERIFY(session->libraryOf() == nullptr);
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
            QCOMPARE(session->getServerName(), QStringLiteral("Home server"));
            QCOMPARE(session->getProfileName(), QStringLiteral("Home server"));
        }
        auto session = makeSession();
        session->start();
        QTRY_COMPARE_WITH_TIMEOUT(session->getServerName(), QStringLiteral("Home server"), 10'000);
        QCOMPARE(session->getServerUrl(), server.url().toString());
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
        QVERIFY(session->getProfileName().isEmpty());
        QCOMPARE(session->getServerName(), server.url().host());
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
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        QCOMPARE(session->getProfileName(), QStringLiteral("First"));
        session->connectToServer(QStringLiteral("Second"), server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(session->getProfileName(), QStringLiteral("Second"), 10'000);
        waitForReadyAndSync(*session);
        QCOMPARE(session->getServerName(), QStringLiteral("Second"));
        QCOMPARE(int(m_wallet->password_count()), 1);

        auto restarted = makeSession();
        restarted->start();
        QTRY_COMPARE_WITH_TIMEOUT(restarted->getServerName(), QStringLiteral("Second"), 10'000);
        waitForReadyAndSync(*restarted);
    }

    void successfulConnectSavesProfileAndPasswordAndSyncs()
    {
        FakeNavidrome server(3, 2, 5);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);

        QVERIFY(session->getErrorMessage().isEmpty());
        QVERIFY(session->getSyncError().isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(songCount(), 30, 10'000);
        QCOMPARE(int(m_wallet->password_count()), 1);
        QCOMPARE(QString::fromUtf8(std::string(m_wallet->first_password()).c_str()), server.password);
        QVERIFY(session->libraryOf() != nullptr);
        QVERIFY(session->writeQueueOf() != nullptr);
        QVERIFY(session->getUsesPlainHttp());
    }

    void theTimeOfTheLastSyncIsKnownAfterASyncAndAfterARestart()
    {
        FakeNavidrome server(3, 2, 5);
        QVERIFY(server.start());
        QDateTime synced;
        {
            auto session = makeSession();
            session->start();
            QVERIFY(!session->getLastSyncTime().isValid());
            connectConfirmed(*session, server.url().toString(), server.user, server.password);
            waitForReadyAndSync(*session);
            QTRY_VERIFY_WITH_TIMEOUT(session->getLastSyncTime().isValid(), 10'000);
            synced = session->getLastSyncTime();
            QVERIFY(synced <= QDateTime::currentDateTimeUtc().addSecs(2));
            QVERIFY(synced >= QDateTime::currentDateTimeUtc().addSecs(-60));
        }
        // The next start reads the time from the cache.
        auto session = makeSession();
        session->start();
        QTRY_COMPARE_WITH_TIMEOUT(session->getLastSyncTime().isValid() ? session->getLastSyncTime().toSecsSinceEpoch() : 0, synced.toSecsSinceEpoch(), 10'000);
        waitForReadyAndSync(*session);
        // The new sync does not move the time back. It ends later than the first one, or in the same second.
        QTRY_VERIFY_WITH_TIMEOUT(session->getLastSyncTime() >= synced, 10'000);
        // A server that goes away takes the time with it.
        session->forgetServer();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getLastSyncTime().isValid(), 10'000);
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
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(int(m_wallet->password_count()), 0);

        auto second = makeSession();
        second->start();
        QTest::qWait(200);
        QCOMPARE(second->getState(), State::NoServer);
        QVERIFY(second->getErrorMessage().isEmpty());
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
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::NoServer);
        const QString message = session->getErrorMessage();
        QVERIFY2(message.startsWith(QLatin1String("The certificate of the server is not trusted: ")), qPrintable(message));
        QVERIFY2(!message.contains(QLatin1String("handshake")), qPrintable(message));
        QVERIFY(!session->getUsesPlainHttp());
        QCOMPARE(int(m_wallet->password_count()), 0);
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
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(session->getErrorMessage(), QStringLiteral("The server does not answer with HTTPS. Try http:// instead."));
        QCOMPARE(int(m_wallet->password_count()), 0);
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
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::NoServer);
        QVERIFY(session->getErrorMessage().contains(QLatin1String("Cannot reach")));
    }

    void invalidInputGivesAnErrorWithoutARequest()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, QString(), QStringLiteral("ann"), QStringLiteral("x"));
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 10'000);
        connectConfirmed(*session, server.url().toString(), QStringLiteral("ann"), QString());
        // The text of the second error shows that the second input was read.
        QTRY_COMPARE_WITH_TIMEOUT(session->getErrorMessage(), QStringLiteral("Enter the password."), 10'000);
        QCOMPARE(session->getState(), State::NoServer);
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
        QTRY_COMPARE_WITH_TIMEOUT(session->getServerUrl(), server.url().toString(), 10'000);
        QCOMPARE(session->getServerName(), server.url().host());
        QCOMPARE(session->getUserName(), server.user);
        waitForReadyAndSync(*session);
        QTRY_COMPARE_WITH_TIMEOUT(songCount(), 30, 10'000);
        QCOMPARE(int(m_wallet->password_count()), 1);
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
        m_wallet->clear();
        auto session = makeSession();
        session->start();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 10'000);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(session->getUserName(), server.user);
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
        m_wallet->set_failure(::rust::Str("no wallet"));
        auto session = makeSession();
        session->start();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 10'000);
        QCOMPARE(session->getState(), State::NoServer);
        QVERIFY(session->getErrorMessage().contains(QLatin1String("no wallet")));
    }

    void walletFailureOnSaveKeepsTheSessionAndWarns()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        m_wallet->set_failure(::rust::Str("no wallet"));
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        QTRY_VERIFY_WITH_TIMEOUT(session->getErrorMessage().contains(QLatin1String("no wallet")), 10'000);
        QCOMPARE(int(m_wallet->password_count()), 0);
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
        QTRY_VERIFY_WITH_TIMEOUT(!session->getSyncError().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::Ready);
        QCOMPARE(songCount(), 8);
        QVERIFY(!session->getSyncNeedsSignIn());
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
        const std::string key(m_wallet->first_key());
        m_wallet->set_password(::rust::Str(key), ::rust::Str("old password"));
        auto session = makeSession();
        session->start();
        QTRY_VERIFY_WITH_TIMEOUT(session->getSyncNeedsSignIn(), 15'000);
        QCOMPARE(session->getState(), State::Ready);

        session->signInAgain();
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        QCOMPARE(session->getUserName(), server.user);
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
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        QTRY_COMPARE_WITH_TIMEOUT(int(m_wallet->password_count()), 0, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(session->libraryOf() == nullptr, 10'000);

        auto second = makeSession();
        second->start();
        QTest::qWait(200);
        QCOMPARE(second->getState(), State::NoServer);
        QVERIFY(second->getServerUrl().isEmpty());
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
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        // No question: the confirmation of the profile stays. The backend goes on to Ready.
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::Ready, 15'000);
        QVERIFY(!session->getAwaitingPlainHttpConfirmation());
        waitForReadyAndSync(*session);
        QCOMPARE(int(m_wallet->password_count()), 1);
    }

    void plainHttpWaitsForConfirmation()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        QSignalSpy spy(session.get(), &Backend::plainHttpConfirmationChanged);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QTRY_VERIFY_WITH_TIMEOUT(session->getAwaitingPlainHttpConfirmation(), 10'000);
        QCOMPARE(spy.count(), 1);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(int(m_wallet->password_count()), 0);

        session->confirmPlainHttp();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getAwaitingPlainHttpConfirmation(), 10'000);
        waitForReadyAndSync(*session);
    }

    void cancelledPlainHttpDoesNotConnect()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QTRY_VERIFY_WITH_TIMEOUT(session->getAwaitingPlainHttpConfirmation(), 10'000);
        session->cancelPlainHttp();
        QTRY_VERIFY_WITH_TIMEOUT(!session->getAwaitingPlainHttpConfirmation(), 10'000);
        QCOMPARE(session->getState(), State::NoServer);
        QCOMPARE(int(m_wallet->password_count()), 0);
        // A later confirm has nothing to do.
        session->confirmPlainHttp();
        QTest::qWait(300);
        QCOMPARE(session->getState(), State::NoServer);
    }

    void failedConnectDoesNotStoreTheConfirmation()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, QStringLiteral("wrong"));
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QCOMPARE(session->getState(), State::NoServer);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QTRY_VERIFY_WITH_TIMEOUT(session->getAwaitingPlainHttpConfirmation(), 10'000);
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
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::Ready, 15'000);
        QVERIFY(!session->getAwaitingPlainHttpConfirmation());
        waitForReadyAndSync(*session);

        // Another address is another confirmation, also for the same host.
        session->signInAgain();
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::NoServer, 10'000);
        const QString otherAddress = server.url().toString() + QLatin1String("/other");
        session->connectToServer(QString(), otherAddress, server.user, server.password);
        QTRY_VERIFY_WITH_TIMEOUT(session->getAwaitingPlainHttpConfirmation(), 10'000);
    }

    void encryptedAddressNeedsNoConfirmation()
    {
        auto session = makeSession();
        session->start();
        session->connectToServer(QString(), QStringLiteral("https://127.0.0.1:1"), QStringLiteral("ann"), QStringLiteral("x"));
        QVERIFY(!session->getAwaitingPlainHttpConfirmation());
        // The attempt ends with an error: nobody listens on the port. There was no question before it.
        QTRY_VERIFY_WITH_TIMEOUT(!session->getErrorMessage().isEmpty(), 15'000);
        QVERIFY(!session->getAwaitingPlainHttpConfirmation());
    }

    // The cases below are new. They check the parts of the backend and what the class Session did with them.

    void theLibraryAndTheWriteQueueExistWhileTheStateIsReady()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        QVERIFY(session->offlineModeOf() != nullptr);
        QVERIFY(session->libraryOf() == nullptr);
        QVERIFY(session->writeQueueOf() == nullptr);
        QSignalSpy libraryChanged(session.get(), &Backend::libraryChanged);
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        waitForReadyAndSync(*session);
        QVERIFY(libraryChanged.count() >= 1);
        QVERIFY(session->libraryOf() != nullptr);
        QCOMPARE(session->writeQueueOf()->getPendingCount(), 0);
        QVERIFY(session->libraryOf()->parent() == session.get());
        session->forgetServer();
        QTRY_VERIFY_WITH_TIMEOUT(session->libraryOf() == nullptr, 10'000);
        QVERIFY(session->writeQueueOf() == nullptr);
    }

    void theLibraryServiceTellsThatTheCacheChanged()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto session = makeSession();
        session->start();
        connectConfirmed(*session, server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), State::Ready, 15'000);
        auto *library = session->libraryOf();
        QVERIFY(library != nullptr);
        QSignalSpy spy(library, &Rust::LibraryService::libraryChanged);
        QTRY_VERIFY_WITH_TIMEOUT(spy.count() >= 1, 30'000);
    }

    void theOfflineModeFollowsTheChoiceOfTheUser()
    {
        auto session = makeSession();
        session->start();
        auto *offline = session->offlineModeOf();
        QVERIFY(offline != nullptr);
        QCOMPARE(offline->getState(), Rust::OfflineMode::OfflineModeState::Online);
        QVERIFY(!offline->getOffline());
        QVERIFY(offline->getGroupAvailable());
        QSignalSpy state(offline, &Rust::OfflineMode::stateChanged);
        QSignalSpy manual(offline, &Rust::OfflineMode::manualOfflineChanged);
        QVERIFY(offline->setManualOffline(true));
        QTRY_COMPARE_WITH_TIMEOUT(offline->getState(), Rust::OfflineMode::OfflineModeState::OfflineManual, 10'000);
        QVERIFY(offline->getOffline());
        QVERIFY(offline->getManualOffline());
        QVERIFY(!offline->getGroupAvailable());
        QCOMPARE(state.count(), 1);
        QCOMPARE(manual.count(), 1);
        QCOMPARE(manual.takeFirst().at(0).toBool(), true);
    }

    void startPopulatesSavedStateImmediatelyBeforeConnect()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        {
            auto first = makeSession();
            first->start();
            QCOMPARE(first->getState(), State::NoServer);
            QVERIFY(first->getErrorMessage().isEmpty());
            first->connectToServer(QStringLiteral("Home server"), server.url().toString(), server.user, server.password);
            first->confirmPlainHttp();
            waitForReadyAndSync(*first);
        }

        auto silent = makeWallet();
        silent->set_silent(true);
        auto session = makeSession(*silent);
        session->start();
        // Immediately after start() returns (with a silent wallet and no connectToServer()), initial state is populated.
        QCOMPARE(session->getState(), State::Connecting);
        QCOMPARE(session->getServerName(), QStringLiteral("Home server"));
        QCOMPARE(session->getProfileName(), QStringLiteral("Home server"));
        QCOMPARE(session->getServerUrl(), server.url().toString());
        QCOMPARE(session->getUserName(), server.user);
        QVERIFY(session->getUsesPlainHttp());
        QVERIFY(session->libraryOf() == nullptr);
        QCOMPARE(session->offlineModeOf()->getState(), Rust::OfflineMode::OfflineModeState::Online);
        QVERIFY(session->offlineModeOf()->getGroupAvailable());
    }

    void theContractOfTheBackendStaysTheSame()
    {
        // The registration (name, singleton) is in qmltypes.h and in tst_qmlcontract. Here the members of the Rust classes are the members of the C++ classes.
        struct Row {
            const char *file;
            const QMetaObject *type;
            const QMetaObject *extension;
        };
        const Row rows[] = {
            {"Session", &Backend::staticMetaObject, &BackendEnums::staticMetaObject},
            {"LibraryService", &Rust::LibraryService::staticMetaObject, nullptr},
            {"OfflineMode", &Rust::OfflineMode::staticMetaObject, &OfflineModeEnums::staticMetaObject},
            {"WriteQueue", &Rust::WriteQueue::staticMetaObject, nullptr},
        };
        for (const Row &row : rows) {
            QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/") + QLatin1String(row.file) + QLatin1String(".json"));
            QVERIFY2(file.open(QIODevice::ReadOnly), row.file);
            QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
            golden.remove(QStringLiteral("qml"));
            const QByteArray goldenText = QJsonDocument(golden).toJson();
            const QByteArray actualText = QJsonDocument(dumpContract(*row.type, row.extension)).toJson();
            QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
        }
    }
};

QTEST_MAIN(TestBackendRs)
#include "tst_backend.moc"
