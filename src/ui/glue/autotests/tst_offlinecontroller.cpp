// SPDX-License-Identifier: GPL-3.0-or-later
// The offline object of the user interface: the state of the pins in memory, the flow of the first folder choice, the progress of the
// downloads, and the list of the pins. These tests use the fake server and temporary folders only.
#include "core/offline/offlinemanager.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/offlinecontroller.h"
#include "ui/glue/offlineerrortext.h"
#include "ui/glue/offlinepinsmodel.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
constexpr int kLongWait = 30'000;
const QString kAlbum = QStringLiteral("al0-0");
const QString kOtherAlbum = QStringLiteral("al0-1");
} // namespace

class TestOfflineController : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;

    /// The objects of the application, as the composition root makes them.
    struct App {
        explicit App(TestOfflineController *test, bool folderChosen = true)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , offline(session.transport())
            , settings(KSharedConfig::openConfig(test->m_config.filePath(QStringLiteral("araeplayrc")), KConfig::SimpleConfig))
        {
            offline.downloader()->setFreeSpaceFunction([](const QString &) {
                return kPlentyOfSpace;
            });
            offline.downloader()->setRetryDelays({0, 0, 0});
            if (folderChosen) {
                settings.setOfflineSettings(OfflineSettings::fromStored(test->m_data.filePath(QStringLiteral("offline")), QStringLiteral("original"), true));
            }
            binding = std::make_unique<OfflineBinding>(&session, &offline, nullptr, &settings);
            controller = std::make_unique<OfflineController>(&session, &offline, &settings);
            session.offlineMode()->setProbeIntervalMs(100);
        }

        void connectToServer(FakeNavidrome &server)
        {
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), kLongWait);
        }

        /// Pin and wait until all files of the pin are on the disk.
        bool pinAndWait(OfflineController::Kind kind, const QString &id, int expectedFiles)
        {
            controller->setPinned(kind, id, id, true);
            return QTest::qWaitFor(
                [&]() {
                    return offline.localFiles()->count() == expectedFiles && controller->waitingCount() == 0;
                },
                kLongWait);
        }

        Session session;
        OfflineManager offline;
        AppSettings settings;
        std::unique_ptr<OfflineBinding> binding;
        std::unique_ptr<OfflineController> controller;
    };

    static std::unique_ptr<FakeNavidrome> makeServer(int songsPerAlbum = 3)
    {
        auto server = std::make_unique<FakeNavidrome>(1, 2, songsPerAlbum);
        server->serveSongFiles = true;
        if (!server->start()) {
            return nullptr;
        }
        return server;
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

    // 1.
    void isPinnedIsTrueAtOnceAfterSetPinned()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;

        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("Album"), true);
        QVERIFY(c.isPinned(OfflineController::Album, kAlbum));
        QVERIFY(!c.hasPins());
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);
        QVERIFY(c.isPinned(OfflineController::Album, kAlbum));
        QVERIFY(!c.isPinned(OfflineController::Album, kOtherAlbum));
    }

    // 2.
    void aFailedPinGivesOneMessageAndTheCheckMarkGoesBack()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QSignalSpy messages(&c, &OfflineController::message);

        server->failingEndpoint = QStringLiteral("getAlbum");
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("Blue"), true);
        QVERIFY(c.isPinned(OfflineController::Album, kAlbum));
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
        QVERIFY(messages.first().at(0).toString().contains(QStringLiteral("Blue")));
        QTest::qWait(300);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!c.hasPins());
    }

    // 3.
    void aPinBeforeTheFolderChoiceAsksForTheFolderAndConfirmRunsOneSyncAndThePin()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(!c.storageChosen());
        QSignalSpy needed(&c, &OfflineController::folderChoiceNeeded);
        QSignalSpy syncs(&app.offline, &OfflineManager::syncStarted);

        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("Album"), true);
        QCOMPARE(needed.count(), 1);
        QTest::qWait(300);
        QCOMPARE(server->hits(QStringLiteral("/rest/getAlbum")), 0);
        QVERIFY(!c.hasPins());
        QVERIFY(!app.settings.offlineSettings().storageChosen);
        QCOMPARE(syncs.count(), 0);

        const QString folder = m_data.filePath(QStringLiteral("chosen"));
        c.confirmFolder(folder);
        QVERIFY(c.storageChosen());
        QCOMPARE(c.storageDirectory(), folder);
        QVERIFY(app.settings.offlineSettings().storageChosen);
        QCOMPARE(app.settings.offlineSettings().storageDirectory, folder);
        QTRY_COMPARE_WITH_TIMEOUT(syncs.count(), 1, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.offline.localFiles()->count(), 3, kLongWait);
        QCOMPARE(syncs.count(), 1);
        QCOMPARE(needed.count(), 1);
    }

    // 4.
    void cancelFolderChoiceDropsTheRequest()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;

        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("Album"), true);
        const int before = c.revision();
        c.cancelFolderChoice();
        QVERIFY(c.revision() > before);
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
        // The folder that is chosen later makes no pin for the dropped request.
        c.confirmFolder(m_data.filePath(QStringLiteral("chosen")));
        QTest::qWait(500);
        QVERIFY(!c.hasPins());
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
    }

    // 5.
    void confirmFolderWithAFileGivesAMessageAndChangesNoSetting()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QSignalSpy messages(&c, &OfflineController::message);

        const QString file = m_data.filePath(QStringLiteral("a-file"));
        QFile out(file);
        QVERIFY(out.open(QIODevice::WriteOnly));
        out.write("x");
        out.close();

        QVERIFY(!c.folderProblem(file).isEmpty());
        c.confirmFolder(file);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!messages.first().at(0).toString().isEmpty());
        QVERIFY(!c.storageChosen());
        QVERIFY(!app.settings.offlineSettings().storageChosen);
        QVERIFY(app.settings.offlineSettings().storageDirectory.isEmpty());
        c.confirmFolder(QStringLiteral("relative/path"));
        QCOMPARE(messages.count(), 2);
        QVERIFY(!c.storageChosen());
        QVERIFY(c.folderProblem(m_data.filePath(QStringLiteral("not-made-yet"))).isEmpty());
    }

    // 6.
    void aSongGoesFromNotPinnedThroughWaitingToReadyAndAFailedSongKeepsItsReason()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        const QString good = QStringLiteral("s0-0-0");
        const QString bad = QStringLiteral("s0-0-1");

        QCOMPARE(c.songState(good), OfflineController::NotPinned);
        c.pause();
        c.setPinned(OfflineController::Song, good, QStringLiteral("Good"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(good), OfflineController::Waiting, kLongWait);
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(good), OfflineController::Ready, kLongWait);
        QVERIFY(c.stateText(OfflineController::Ready, good) != c.stateText(OfflineController::Waiting, good));

        server->failingSongs.insert(bad);
        c.setPinned(OfflineController::Song, bad, QStringLiteral("Bad"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(bad), OfflineController::Failed, kLongWait);
        QVERIFY(c.stateText(OfflineController::Failed, bad).contains(QStringLiteral("500")));
        // Without a reason the text is short, and a song that no pin needs has no state.
        QVERIFY(!c.stateText(OfflineController::Failed).isEmpty());
        QVERIFY(c.stateText(OfflineController::NotPinned).isEmpty());
        QCOMPARE(c.failedCount(), 1);
        QCOMPARE(c.songState(QStringLiteral("s0-1-0")), OfflineController::NotPinned);
    }

    // 7.
    void anAlbumIsReadyWhenAllSongsAreReadyAndAPlaylistPinDoesNotPinTheAlbum()
    {
        auto server = makeServer();
        QVERIFY(server);
        server->addPlaylist(QStringLiteral("pl-1"), QStringLiteral("Mix"), server->user, false, {QStringLiteral("s0-1-0"), QStringLiteral("s0-1-1")});
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;

        QCOMPARE(c.albumState(kAlbum), OfflineController::NotPinned);
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), OfflineController::Ready, kLongWait);
        QCOMPARE(c.albumState(kOtherAlbum), OfflineController::NotPinned);

        QVERIFY(app.pinAndWait(OfflineController::Playlist, QStringLiteral("pl-1"), 5));
        QTRY_COMPARE_WITH_TIMEOUT(c.playlistState(QStringLiteral("pl-1")), OfflineController::Ready, kLongWait);
        QCOMPARE(c.songState(QStringLiteral("s0-1-0")), OfflineController::Ready);
        QCOMPARE(c.albumState(kOtherAlbum), OfflineController::NotPinned);
        QVERIFY(!c.isPinned(OfflineController::Album, kOtherAlbum));
        QVERIFY(c.isPinned(OfflineController::Playlist, QStringLiteral("pl-1")));
    }

    // 8.
    void aSongWithAFileThatWaitsForANewQualityIsReady()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        const QString song = QStringLiteral("s0-0-0");
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(song), OfflineController::Ready, kLongWait);

        c.pause();
        QSignalSpy messages(&c, &OfflineController::message);
        c.setQuality(QStringLiteral("mp3"), 128);
        c.redownloadAll();
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(c.waitingCount(), 3, kLongWait);
        const int revision = c.revision();
        QTRY_VERIFY_WITH_TIMEOUT(c.revision() > revision, kLongWait);
        QCOMPARE(c.songState(song), OfflineController::Ready);
        QCOMPARE(c.albumState(kAlbum), OfflineController::Ready);
    }

    // 9.
    void anUnpinWorksInOfflineModeAndAPinGivesTheGuardMessage()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);

        QVERIFY(app.session.offlineMode()->setManualOffline(true));
        QSignalSpy messages(&c, &OfflineController::message);
        c.setPinned(OfflineController::Album, kOtherAlbum, QStringLiteral("Other"), true);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!messages.first().at(0).toString().isEmpty());
        QVERIFY(!c.isPinned(OfflineController::Album, kOtherAlbum));
        QCOMPARE(server->hits(QStringLiteral("/rest/getAlbum")), 1);

        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("Album"), false);
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
        QTRY_VERIFY_WITH_TIMEOUT(!c.hasPins(), kLongWait);
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));
        QCOMPARE(messages.count(), 1);
    }

    // 10.
    void theBatchCountsTheFilesOfTheRunAndEndsWithMinusOne()
    {
        auto server = makeServer();
        QVERIFY(server);
        server->latencyMs = 300;
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QCOMPARE(c.batchTotal(), 0);
        QCOMPARE(c.progress(), -1.0);

        int maxDone = 0;
        bool consistent = true;
        connect(&c, &OfflineController::batchChanged, this, [&]() {
            maxDone = qMax(maxDone, c.batchDone());
            consistent = consistent && c.batchDone() <= c.batchTotal() && c.progress() <= 1.0;
        });

        c.pause();
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("A"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.batchTotal(), 3, kLongWait);
        QCOMPARE(c.batchDone(), 0);
        QVERIFY(c.progress() >= 0);
        // A pin during the run raises the total.
        c.setPinned(OfflineController::Album, kOtherAlbum, QStringLiteral("B"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.batchTotal(), 6, kLongWait);
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.progress(), -1.0, kLongWait);
        QCOMPARE(c.batchTotal(), 0);
        QCOMPARE(c.batchDone(), 0);
        QCOMPARE(c.readyCount(), 6);
        QVERIFY(maxDone > 0);
        QVERIFY(consistent);
        QVERIFY(!c.isDownloading());
    }

    // 11.
    void theProblemFollowsTheStopReason()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QCOMPARE(c.problem(), OfflineController::NoProblem);

        app.offline.downloader()->setFreeSpaceFunction([](const QString &) {
            return qint64(0);
        });
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("A"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.problem(), OfflineController::DiskFull, kLongWait);
        QVERIFY(!c.problemText().isEmpty());
        QVERIFY(c.buttonVisible());

        app.offline.downloader()->setFreeSpaceFunction([](const QString &) {
            return kPlentyOfSpace;
        });
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.problem(), OfflineController::NoProblem, kLongWait);
        QVERIFY(c.problemText().isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(c.readyCount(), 3, kLongWait);
    }

    // 12.
    void theRevisionChangesAfterAPinAnUnpinAndAReadyFile()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QSignalSpy changes(&c, &OfflineController::revisionChanged);

        int revision = c.revision();
        c.pause();
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("A"), true);
        QVERIFY(c.revision() > revision);
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);
        revision = c.revision();
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(QStringLiteral("s0-0-0")), OfflineController::Ready, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(c.readyCount(), 3, kLongWait);
        QVERIFY(c.revision() > revision);
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), OfflineController::Ready, kLongWait);

        revision = c.revision();
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("A"), false);
        QVERIFY(c.revision() > revision);
        QTRY_VERIFY_WITH_TIMEOUT(!c.hasPins(), kLongWait);
        QVERIFY(c.revision() > revision + 1);
        QVERIFY(changes.count() >= 4);
    }

    // 13.
    void aChangeOfTheServerClearsTheStateAndReadsThePinsOfTheNewServer()
    {
        auto first = makeServer();
        auto second = makeServer();
        QVERIFY(first && second);
        App app(this);
        app.connectToServer(*first);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);
        QCOMPARE(c.pins()->rowCount(), 1);

        app.session.signInAgain();
        app.session.connectToServer(QString(), second->url().toString(), second->user, second->password);
        app.session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!app.session.isSyncing(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(!c.hasPins(), kLongWait);
        QCOMPARE(c.pins()->rowCount(), 0);
        QCOMPARE(c.songState(QStringLiteral("s0-0-0")), OfflineController::NotPinned);
        QVERIFY(!c.isPinned(OfflineController::Album, kAlbum));

        app.session.signInAgain();
        app.session.connectToServer(QString(), first->url().toString(), first->user, first->password);
        app.session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(c.hasPins(), kLongWait);
        QVERIFY(c.isPinned(OfflineController::Album, kAlbum));
        QCOMPARE(c.pins()->rowCount(), 1);
    }

    // 14.
    void setQualityWritesTheSettingAndIgnoresValuesThatAreNotAllowed()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QCOMPARE(c.format(), QStringLiteral("original"));
        QCOMPARE(c.bitRate(), 0);
        QCOMPARE(c.formats(), (QStringList{QStringLiteral("original"), QStringLiteral("mp3"), QStringLiteral("opus"), QStringLiteral("aac")}));
        QCOMPARE(c.bitRates(), OfflineQuality::allowedBitRates());

        QSignalSpy changed(&c, &OfflineController::qualityChanged);
        c.setQuality(QStringLiteral("opus"), 96);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("opus@96"));
        QCOMPARE(c.format(), QStringLiteral("opus"));
        QCOMPARE(c.bitRate(), 96);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(app.offline.downloader()->quality().key(), QStringLiteral("opus@96"));
        // The folder and the choice stay.
        QVERIFY(app.settings.offlineSettings().storageChosen);

        c.setQuality(QStringLiteral("opus"), 100);
        c.setQuality(QStringLiteral("flac"), 96);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("opus@96"));
        QCOMPARE(changed.count(), 1);

        c.setQuality(QStringLiteral("original"), 0);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("original"));
        QCOMPARE(c.format(), QStringLiteral("original"));
        QCOMPARE(changed.count(), 2);
    }

    // 15.
    void redownloadAllWithNoFileOfAnotherQualityGivesTheAlreadyMessage()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QSignalSpy messages(&c, &OfflineController::message);

        c.redownloadAll();
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QCOMPARE(messages.first().at(0).toString(), QStringLiteral("All songs have this quality already."));
    }

    // 16.
    void theModelInsertsOneRowForANewPinAndChangesOnlyTheRowOfAFinishedFile()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), OfflineController::Ready, kLongWait);
        OfflinePinsModel &model = *c.pins();
        QCOMPARE(model.rowCount(), 1);

        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
        QSignalSpy layouts(&model, &QAbstractItemModel::layoutChanged);
        QSignalSpy changes(&model, &QAbstractItemModel::dataChanged);

        c.pause();
        c.setPinned(OfflineController::Album, kOtherAlbum, QStringLiteral("B"), true);
        QTRY_COMPARE_WITH_TIMEOUT(model.rowCount(), 2, kLongWait);
        QCOMPARE(inserted.count(), 1);
        QCOMPARE(resets.count(), 0);
        QCOMPARE(layouts.count(), 0);
        QCOMPARE(removed.count(), 0);
        const auto rowOf = [&model](const QString &id) {
            for (int row = 0; row < model.rowCount(); ++row) {
                if (model.data(model.index(row, 0), OfflinePinsModel::ItemIdRole).toString() == id) {
                    return row;
                }
            }
            return -1;
        };
        const int otherRow = rowOf(kOtherAlbum);
        QVERIFY(otherRow >= 0);
        QVERIFY(rowOf(kAlbum) >= 0 && rowOf(kAlbum) != otherRow);
        // The old row did not change.
        for (const QList<QVariant> &arguments : changes) {
            QCOMPARE(arguments.at(0).value<QModelIndex>().row(), otherRow);
        }

        changes.clear();
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kOtherAlbum), OfflineController::Ready, kLongWait);
        QVERIFY(!changes.isEmpty());
        for (const QList<QVariant> &arguments : changes) {
            QCOMPARE(arguments.at(0).value<QModelIndex>().row(), otherRow);
            QCOMPARE(arguments.at(1).value<QModelIndex>().row(), otherRow);
        }
        QCOMPARE(model.data(model.index(otherRow, 0), OfflinePinsModel::PlayableCountRole).toInt(), 3);
        QCOMPARE(model.data(model.index(otherRow, 0), OfflinePinsModel::ItemStateRole).toInt(), int(OfflineController::Ready));
        QCOMPARE(resets.count(), 0);
        QCOMPARE(removed.count(), 0);
        QCOMPARE(inserted.count(), 1);
    }

    // 17.
    void changeFolderMovesTheFilesAndANestedFolderGivesTheNestedText()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));

        QSignalSpy finished(&c, &OfflineController::moveFinished);
        const QString target = m_data.filePath(QStringLiteral("moved"));
        c.changeFolder(target);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QCOMPARE(finished.first().at(0).toBool(), true);
        QCOMPARE(finished.first().at(1).toBool(), false);
        QCOMPARE(finished.first().at(2).toString(), QString());
        QCOMPARE(c.storageDirectory(), target);
        QVERIFY(!c.isMoving());
        QVERIFY(QFileInfo::exists(target));
        QTRY_COMPARE_WITH_TIMEOUT(app.offline.localFiles()->count(), 3, kLongWait);

        finished.clear();
        c.changeFolder(target + QStringLiteral("/inside"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QCOMPARE(finished.first().at(0).toBool(), false);
        QCOMPARE(finished.first().at(1).toBool(), false);
        QCOMPARE(finished.first().at(2).toString(), offlineMoveErrorText(StorageMoveError::Nested));
        QCOMPARE(c.storageDirectory(), target);
        QVERIFY(!c.isMoving());
    }

    // The lists of the library read again after a change of the files, only in offline mode.
    void theLibraryListsReadAgainAfterAChangeOfTheFilesOnlyInOfflineMode()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(OfflineController::Album, kAlbum, 3));
        QVERIFY(app.pinAndWait(OfflineController::Album, kOtherAlbum, 6));
        QTRY_COMPARE_WITH_TIMEOUT(c.pins()->rowCount(), 2, kLongWait);
        QTest::qWait(1500);

        // Online, the lists do not depend on the files.
        QSignalSpy changed(app.session.library(), &LibraryService::libraryChanged);
        c.setPinned(OfflineController::Album, kAlbum, QStringLiteral("A"), false);
        QTRY_COMPARE_WITH_TIMEOUT(c.pins()->rowCount(), 1, kLongWait);
        QTest::qWait(1500);
        QCOMPARE(changed.count(), 0);

        // Offline, they do.
        QVERIFY(app.session.offlineMode()->setManualOffline(true));
        QTest::qWait(500);
        changed.clear();
        c.setPinned(OfflineController::Album, kOtherAlbum, QStringLiteral("B"), false);
        QTRY_VERIFY_WITH_TIMEOUT(changed.count() >= 1, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(c.pins()->rowCount(), 0, kLongWait);
    }
};

QTEST_MAIN(TestOfflineController)
#include "tst_offlinecontroller.moc"
