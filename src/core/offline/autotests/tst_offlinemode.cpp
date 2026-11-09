// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. The server stops and starts again to model a lost connection.
#include "core/offline/offlinemode.h"
#include "offlinefixture.h"

#include <QNetworkReply>
#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::OfflineTesting;

namespace
{
/// Make one API call and wait for its answer. The kind of the error, or None.
ApiError::Kind callGenres(Fixture &f)
{
    std::optional<ApiError::Kind> kind;
    f.client->getGenres(&f.probe, [&kind](ApiResult<QList<Genre>> result) {
        kind = result.ok() ? ApiError::Kind::None : result.error().kind;
    });
    waitFor([&kind]() {
        return kind.has_value();
    });
    return kind.value_or(ApiError::Kind::Parse);
}
} // namespace

class TestOfflineMode : public QObject
{
    Q_OBJECT

private:
    struct Setup {
        Setup()
            : mode(&f.transport)
        {
            mode.setClient(f.client.get());
            mode.setProbeIntervalMs(20);
        }
        Fixture f;
        OfflineMode mode;
    };

private Q_SLOTS:
    void startsOnline()
    {
        Setup s;
        QCOMPARE(s.mode.state(), OfflineMode::Online);
        QVERIFY(!s.mode.isOffline());
        QVERIFY(s.mode.groupAvailable());
        QVERIFY(!s.f.transport.isBlocked());
    }

    void manualOfflineBlocksTheRequestsAndTheErrorDoesNotCount()
    {
        Setup s;
        QSignalSpy changed(&s.mode, &OfflineMode::manualOfflineChanged);
        QVERIFY(s.mode.setManualOffline(true));
        QCOMPARE(s.mode.state(), OfflineMode::OfflineManual);
        QVERIFY(!s.mode.groupAvailable());
        QCOMPARE(changed.count(), 1);
        QVERIFY(s.f.transport.isBlocked());

        s.f.server.clearHits();
        for (int i = 0; i < 6; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::Offline);
        }
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getGenres")), 0);
        QCOMPARE(s.mode.state(), OfflineMode::OfflineManual);

        // A cover and a stream use the same gate.
        QNetworkReply *reply = s.f.transport.get(HttpTransport::makeRequest(s.f.client->coverArtUrl(QStringLiteral("x"))));
        std::optional<ApiError::Kind> kind;
        connect(reply, &QNetworkReply::finished, &s.f.probe, [&]() {
            kind = HttpTransport::takeBody(reply).error().kind;
        });
        QVERIFY(waitFor([&kind]() {
            return kind.has_value();
        }));
        QCOMPARE(*kind, ApiError::Kind::Offline);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getCoverArt")), 0);
    }

    void thePingPassesTheGate()
    {
        Setup s;
        s.mode.setManualOffline(true);
        s.f.server.clearHits();
        std::optional<bool> ok;
        s.f.client->ping(&s.f.probe, [&ok](ApiResult<ServerInfo> result) {
            ok = result.ok();
        });
        QVERIFY(waitFor([&ok]() {
            return ok.has_value();
        }));
        QVERIFY(*ok);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/ping")), 1);
    }

    void connectionFailuresSwitchToOfflineAndTheProbeComesBack()
    {
        Setup s;
        QSignalSpy wentOffline(&s.mode, &OfflineMode::wentOffline);
        QSignalSpy wentOnline(&s.mode, &OfflineMode::wentOnline);
        s.f.server.http().stop();
        for (int i = 0; i < OfflineMode::kFailuresBeforeOffline - 1; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::Network);
            QCOMPARE(s.mode.state(), OfflineMode::Online);
        }
        QCOMPARE(callGenres(s.f), ApiError::Kind::Network);
        QCOMPARE(s.mode.state(), OfflineMode::OfflineAutomatic);
        QCOMPARE(wentOffline.count(), 1);
        // The next request is not sent.
        QCOMPARE(callGenres(s.f), ApiError::Kind::Offline);

        // The probe runs while the server is down and does not end the state.
        QTest::qWait(150);
        QCOMPARE(s.mode.state(), OfflineMode::OfflineAutomatic);

        QVERIFY(s.f.server.http().start());
        QVERIFY(waitFor([&]() {
            return s.mode.state() == OfflineMode::Online;
        }));
        QCOMPARE(wentOnline.count(), 1);
        QVERIFY(!s.f.transport.isBlocked());
        QCOMPARE(callGenres(s.f), ApiError::Kind::None);
    }

    void aSuccessResetsTheCount()
    {
        Setup s;
        for (int round = 0; round < 3; ++round) {
            s.f.server.http().stop();
            for (int i = 0; i < OfflineMode::kFailuresBeforeOffline - 1; ++i) {
                QCOMPARE(callGenres(s.f), ApiError::Kind::Network);
            }
            QVERIFY(s.f.server.http().start());
            QCOMPARE(callGenres(s.f), ApiError::Kind::None);
        }
        QCOMPARE(s.mode.state(), OfflineMode::Online);
    }

    void answersOfTheServerNeverCount()
    {
        Setup s;
        // An HTTP error status (a proxy in front of a server that is down).
        s.f.server.offline = true;
        for (int i = 0; i < 2 * OfflineMode::kFailuresBeforeOffline; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::Http);
        }
        s.f.server.offline = false;
        // An error of the API.
        s.f.server.failingEndpoint = QStringLiteral("getGenres");
        for (int i = 0; i < 2 * OfflineMode::kFailuresBeforeOffline; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::Server);
        }
        s.f.server.failingEndpoint.clear();
        QCOMPARE(s.mode.state(), OfflineMode::Online);
    }

    void aSlowAnswerNeverCounts()
    {
        Setup s;
        s.f.server.latencyMs = 300;
        for (int i = 0; i < 2 * OfflineMode::kFailuresBeforeOffline; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::None);
        }
        QCOMPARE(s.mode.state(), OfflineMode::Online);
    }

    void aFailedCoverNeverCounts()
    {
        Setup s;
        s.f.server.http().stop();
        for (int i = 0; i < 2 * OfflineMode::kFailuresBeforeOffline; ++i) {
            QNetworkReply *reply = s.f.transport.get(HttpTransport::makeRequest(s.f.client->coverArtUrl(QStringLiteral("x"))));
            std::optional<ApiError::Kind> kind;
            connect(reply, &QNetworkReply::finished, &s.f.probe, [&]() {
                kind = HttpTransport::takeBody(reply).error().kind;
            });
            QVERIFY(waitFor([&kind]() {
                return kind.has_value();
            }));
            QCOMPARE(*kind, ApiError::Kind::Network);
        }
        QCOMPARE(s.mode.state(), OfflineMode::Online);
    }

    void aGroupNeverSwitchesTheModeByItself()
    {
        Setup s;
        s.mode.setGroupActive(true);
        s.f.server.http().stop();
        for (int i = 0; i < 2 * OfflineMode::kFailuresBeforeOffline; ++i) {
            QCOMPARE(callGenres(s.f), ApiError::Kind::Network);
        }
        QCOMPARE(s.mode.state(), OfflineMode::Online);
        // The user cannot choose offline mode in a group either.
        QVERIFY(!s.mode.setManualOffline(true));
        QCOMPARE(s.mode.state(), OfflineMode::Online);

        s.mode.setGroupActive(false);
        for (int i = 0; i < OfflineMode::kFailuresBeforeOffline; ++i) {
            callGenres(s.f);
        }
        QCOMPARE(s.mode.state(), OfflineMode::OfflineAutomatic);
    }

    void theStartWithTheServerDownGoesOffline()
    {
        Setup s;
        QSignalSpy startedOffline(&s.mode, &OfflineMode::startedOffline);
        s.f.server.http().stop();
        s.mode.start();
        QVERIFY(waitFor([&]() {
            return s.mode.state() == OfflineMode::OfflineAutomatic;
        }));
        QCOMPARE(startedOffline.count(), 1);
    }

    void theStartWithTheServerUpSendsWentOnline()
    {
        Setup s;
        QSignalSpy wentOnline(&s.mode, &OfflineMode::wentOnline);
        s.mode.start();
        QVERIFY(waitFor([&]() {
            return wentOnline.count() == 1;
        }));
        QCOMPARE(s.mode.state(), OfflineMode::Online);
    }

    void theStartKeepsAManualChoice()
    {
        Setup s;
        s.mode.setManualOffline(true);
        s.f.server.clearHits();
        s.mode.start();
        QTest::qWait(100);
        QCOMPARE(s.mode.state(), OfflineMode::OfflineManual);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/ping")), 0);
    }

    void goOnlineLeavesTheManualChoiceAndProbes()
    {
        Setup s;
        s.mode.setManualOffline(true);
        QSignalSpy changed(&s.mode, &OfflineMode::manualOfflineChanged);
        QSignalSpy wentOnline(&s.mode, &OfflineMode::wentOnline);
        s.mode.goOnline();
        QVERIFY(waitFor([&]() {
            return s.mode.state() == OfflineMode::Online;
        }));
        QCOMPARE(wentOnline.count(), 1);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(changed.first().first().toBool(), false);
    }

    void aFailedProbeOfTheUserKeepsTheOfflineState()
    {
        Setup s;
        s.mode.setProbeIntervalMs(60'000);
        s.mode.setManualOffline(true);
        s.f.server.http().stop();
        QSignalSpy failed(&s.mode, &OfflineMode::goOnlineFailed);
        s.mode.goOnline();
        QVERIFY(waitFor([&]() {
            return failed.count() == 1;
        }));
        QVERIFY(s.mode.isOffline());
        QCOMPARE(s.mode.state(), OfflineMode::OfflineAutomatic);
    }

    void noClientMeansNoProbe()
    {
        Setup s;
        s.f.server.http().stop();
        for (int i = 0; i < OfflineMode::kFailuresBeforeOffline; ++i) {
            callGenres(s.f);
        }
        QCOMPARE(s.mode.state(), OfflineMode::OfflineAutomatic);
        s.mode.setClient(nullptr);
        QCOMPARE(s.mode.state(), OfflineMode::Online);
        QVERIFY(!s.mode.isProbing());
    }
};

QTEST_MAIN(TestOfflineMode)
#include "tst_offlinemode.moc"
