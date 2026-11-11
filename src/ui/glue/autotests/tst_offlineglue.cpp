// SPDX-License-Identifier: GPL-3.0-or-later
// The offline cache in the application: the binding to the session and the settings, and the cover provider. These tests use the fake
// server and temporary folders only.
#include "core/offline/offlinemanager.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
constexpr int kLongWait = 30'000;
} // namespace

class TestOfflineGlue : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;

    struct Fixture {
        explicit Fixture(TestOfflineGlue *test)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , offline(session.transport())
            , settings(KSharedConfig::openConfig(test->m_config.filePath(QStringLiteral("araeplayrc")), KConfig::SimpleConfig))
        {
            offline.downloader()->setFreeSpaceFunction([](const QString &) {
                return kPlentyOfSpace;
            });
            offline.downloader()->setRetryDelays({0, 0, 0});
            provider = std::make_unique<CoverArtImageProvider>(&session);
        }

        void connectToServer(FakeNavidrome &server)
        {
            binding = std::make_unique<OfflineBinding>(&session, &offline, nullptr, &settings);
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), kLongWait);
        }

        /// Ask the provider for a cover and wait for the image. A null image is a cover that no source could give.
        QImage cover(const QString &id, int side)
        {
            std::unique_ptr<QQuickImageResponse> response(provider->requestImageResponse(id, QSize(side, side)));
            bool done = false;
            QObject::connect(response.get(), &QQuickImageResponse::finished, response.get(), [&done]() {
                done = true;
            });
            if (!QTest::qWaitFor([&done]() { return done; }, kLongWait)) {
                return {};
            }
            std::unique_ptr<QQuickTextureFactory> factory(response->textureFactory());
            return factory ? factory->image() : QImage();
        }

        Session session;
        OfflineManager offline;
        AppSettings settings;
        std::unique_ptr<OfflineBinding> binding;
        std::unique_ptr<CoverArtImageProvider> provider;
    };

    static bool pin(Fixture &f, PinKind kind, const QString &id)
    {
        QSignalSpy finished(&f.offline, &OfflineManager::pinFinished);
        f.offline.pin(kind, id);
        if (!QTest::qWaitFor([&]() { return !finished.isEmpty(); }, kLongWait) || finished.first().at(2).value<PinError>() != PinError::None) {
            return false;
        }
        return QTest::qWaitFor([&]() { return f.offline.downloader()->isIdle(); }, kLongWait);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        qRegisterMetaType<OfflineSettings>();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
        m_credentials.passwords.clear();
    }

    void theStoredSettingsReachTheManagerAndFollowChanges()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        Fixture f(this);
        const QString root = m_data.filePath(QStringLiteral("files"));
        f.settings.setOfflineSettings(OfflineSettings::fromStored(root, QStringLiteral("mp3@128"), true));
        f.connectToServer(server);
        QCOMPARE(f.offline.settings().storageDirectory, root);
        QCOMPARE(f.offline.settings().quality.key(), QStringLiteral("mp3@128"));
        QVERIFY(f.offline.storageChosen());
        QCOMPARE(f.offline.downloader()->quality().key(), QStringLiteral("mp3@128"));
        QVERIFY(f.offline.downloader()->stopReason() != OfflineDownloader::StopReason::NoServer);

        f.settings.setOfflineSettings(OfflineSettings::fromStored(root, QStringLiteral("original"), true));
        QCOMPARE(f.offline.downloader()->quality().key(), QStringLiteral("original"));
    }

    void aNewFolderOfTheManagerIsStoredInTheSettings()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        Fixture f(this);
        f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        f.connectToServer(server);
        QVERIFY(pin(f, PinKind::Album, QStringLiteral("al0-0")));

        const QString target = m_data.filePath(QStringLiteral("moved"));
        QSignalSpy finished(&f.offline, &OfflineManager::storageMoveFinished);
        f.offline.changeStorageDirectory(target);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QVERIFY(finished.first().at(0).toBool());
        QCOMPARE(f.settings.offlineSettings().storageDirectory, target);
        QVERIFY(f.settings.offlineSettings().storageChosen);
        QCOMPARE(f.offline.storageRoot(), target);
    }

    void withoutAServerNothingRuns()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        Fixture f(this);
        f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        f.connectToServer(server);
        QVERIFY(f.offline.downloader()->stopReason() != OfflineDownloader::StopReason::NoServer);
        f.session.forgetServer();
        QCOMPARE(f.offline.downloader()->stopReason(), OfflineDownloader::StopReason::NoServer);
        QCOMPARE(f.offline.localFiles()->count(), 0);
    }

    void thePinsSyncAfterTheSyncOfTheLibraryAndOnlyWithAFolder()
    {
        for (const bool chosen : {true, false}) {
            QDir(m_data.path()).removeRecursively();
            QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
            m_credentials.passwords.clear();
            FakeNavidrome server(1, 1, 2);
            server.serveSongFiles = true;
            QVERIFY(server.start());
            Fixture f(this);
            f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), chosen));
            QSignalSpy started(&f.offline, &OfflineManager::syncStarted);
            f.connectToServer(server);
            if (chosen) {
                QTRY_COMPARE_WITH_TIMEOUT(started.count(), 1, kLongWait);
            } else {
                QTest::qWait(500);
                QCOMPARE(started.count(), 0);
                // A pin is stored, and nothing is downloaded. The manager says why.
                QSignalSpy notChosen(&f.offline, &OfflineManager::storageNotChosen);
                QSignalSpy pinned(&f.offline, &OfflineManager::pinFinished);
                f.offline.pin(PinKind::Song, QStringLiteral("s0-0-0"));
                QTRY_COMPARE_WITH_TIMEOUT(pinned.count(), 1, kLongWait);
                QCOMPARE(notChosen.count(), 1);
                QTest::qWait(300);
                QVERIFY(server.streamCalls.isEmpty());
                QCOMPARE(f.offline.downloader()->stopReason(), OfflineDownloader::StopReason::NoStorage);
            }
        }
    }

    void anOfflineCoverCausesNoRequestAndWorksWithoutTheServer()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        Fixture f(this);
        f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        f.connectToServer(server);
        QVERIFY(pin(f, PinKind::Album, QStringLiteral("al0-0")));
        const QString coverId = QStringLiteral("al-al0-0");
        QVERIFY(QFileInfo::exists(f.offline.localFiles()->coverPath(coverId)));

        // The server answers, and no request is made. Every size gets the file.
        server.clearHits();
        for (const int side : {64, 256, 512, 1024}) {
            QVERIFY2(!f.cover(coverId, side).isNull(), qPrintable(QString::number(side)));
        }
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 0);

        // The server is stopped: the cover still shows.
        server.http().stop();
        QVERIFY(!f.cover(coverId, 128).isNull());
        // A cover that the cache does not have needs the server, and there is none.
        QVERIFY(f.cover(QStringLiteral("other-cover"), 128).isNull());
    }

    void aMissingOfflineCoverFileFallsBackToTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        Fixture f(this);
        f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        f.connectToServer(server);
        QVERIFY(pin(f, PinKind::Album, QStringLiteral("al0-0")));
        const QString coverId = QStringLiteral("al-al0-0");
        const QString file = f.offline.localFiles()->coverPath(coverId);
        QVERIFY(QFile::remove(file));
        server.clearHits();

        QVERIFY(!f.cover(coverId, 128).isNull());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
        // The second request comes from the cover cache.
        QVERIFY(!f.cover(coverId, 128).isNull());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);

        // A file that is not an image gives the same fallback.
        QFile broken(file);
        QVERIFY(broken.open(QIODevice::WriteOnly));
        broken.write("not an image");
        broken.close();
        QVERIFY(!f.cover(coverId, 128).isNull());
    }

    void withoutAChosenFolderTheCoversComeFromTheServer()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f(this);
        f.connectToServer(server);
        QVERIFY(!f.offline.localFiles()->hasStorage());
        server.clearHits();
        QVERIFY(!f.cover(QStringLiteral("al-al0-0"), 64).isNull());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    void storedLyricsAreUsedThroughTheLyricsService()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        server.lyrics.insert(QStringLiteral("s0-0-1"), {false, 0, {{0, QStringLiteral("stored line")}}});
        QVERIFY(server.start());
        LrclibClient lrclib{LrclibClient::Options{}};
        LyricsService lyrics(&lrclib);
        Fixture f(this);
        f.settings.setOfflineSettings(OfflineSettings::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        f.binding = std::make_unique<OfflineBinding>(&f.session, &f.offline, &lyrics, &f.settings);
        f.session.start();
        f.session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session.isSyncing(), kLongWait);
        lyrics.setClient(f.session.subsonic());
        QVERIFY(pin(f, PinKind::Album, QStringLiteral("al0-0")));

        // The server cannot be reached. The stored lyrics answer.
        server.http().stop();
        LyricsResult found = LyricsResult::failed();
        QTRY_VERIFY_WITH_TIMEOUT(
            [&]() {
                lyrics.cache().clear();
                bool done = false;
                lyrics.fetch({QStringLiteral("s0-0-1"), QStringLiteral("A"), QStringLiteral("T"), QString(), 0}, &lyrics, [&](LyricsResult answer) {
                    found = std::move(answer);
                    done = true;
                });
                QTest::qWaitFor([&done]() { return done; }, kLongWait);
                return found.isFound();
            }(),
            kLongWait);
        QCOMPARE(found.lyrics.lines.first().text, QStringLiteral("stored line"));
    }
};

QTEST_MAIN(TestOfflineGlue)
#include "tst_offlineglue.moc"
