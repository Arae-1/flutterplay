// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_offlinecontroller.cpp to the Rust object OfflineController and its list OfflinePinsModel (crate
// araeplay_desktop, module offline). The core runs on the fake server, as in the application. The case names are the names of
// tst_offlinecontroller.cpp.
//
// DIFFERENCES FROM tst_offlinecontroller.cpp (see the report of the slice):
//  - The stored settings go through the C++ OfflineSettingsStore (AppSettings), as the application does it.
//  - The core runs the downloads. The test hooks of testing.rs give the fast retries, the free space, the probe interval, the number
//    of syncs, and the number of the files on the disk (offline_sync_starts, offline_ready_files).
//  - The object has no 250 ms throttle of the revision and of the progress: the core coalesces the states. The revision goes up in the
//    same step as the counts, so aSongWithAFileThatWaitsForANewQualityIsReady reads the revision before the new quality.
//  - setQualityWritesTheSettingAndIgnoresValuesThatAreNotAllowed does not read the quality of the downloader: the object does not give
//    it. The case aSongWithAFileThatWaitsForANewQualityIsReady shows that the new quality reaches the core.
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/offline.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "offlineapp.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/offlineerrortext.h"
#include "ui/glue/offlinesettingsstore.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int kLongWait = 30'000;
const QString kAlbum = QStringLiteral("al0-0");
const QString kOtherAlbum = QStringLiteral("al0-1");

using Kind = Rust::OfflineController::OfflineControllerKind;
using ItemState = Rust::OfflineController::OfflineControllerItemState;
using Problem = Rust::OfflineController::OfflineControllerProblem;
} // namespace

class TestOfflineControllerRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    OfflineApp::Dirs dirs()
    {
        return {m_data.path(), m_cache.path(), m_config.path(), &m_wallet};
    }

    /// The objects of the application. The settings are the C++ settings, and the store gives them to the Rust object. A first run has no
    /// chosen folder.
    struct App : OfflineApp {
        explicit App(TestOfflineControllerRs *test, bool folderChosen = true)
            : OfflineApp(test->dirs(),
                         folderChosen ? std::optional<OfflineSettings>(OfflineSettings::fromStored(test->m_data.filePath(QStringLiteral("offline")), QStringLiteral("original"), true))
                                      : std::nullopt)
        {
        }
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

    static int intOf(const Rust::OfflineController &c, const char *name)
    {
        return c.property(name).toInt();
    }

    static bool boolOf(const Rust::OfflineController &c, const char *name)
    {
        return c.property(name).toBool();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
        QVERIFY(m_config.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
    }

    void cleanup()
    {
        stop_test_app();
    }

    // 1.
    void isPinnedIsTrueAtOnceAfterSetPinned()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;

        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("Album"), true);
        QVERIFY(c.isPinned(Kind::Album, kAlbum));
        QVERIFY(!boolOf(c, "hasPins"));
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);
        QVERIFY(c.isPinned(Kind::Album, kAlbum));
        QVERIFY(!c.isPinned(Kind::Album, kOtherAlbum));
    }

    // 2.
    void aFailedPinGivesOneMessageAndTheCheckMarkGoesBack()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QSignalSpy messages(&c, &Rust::OfflineController::message);

        server->failingEndpoint = QStringLiteral("getAlbum");
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("Blue"), true);
        QVERIFY(c.isPinned(Kind::Album, kAlbum));
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
        QVERIFY(messages.first().at(0).toString().contains(QStringLiteral("Blue")));
        QTest::qWait(300);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!boolOf(c, "hasPins"));
    }

    // 3.
    void aPinBeforeTheFolderChoiceAsksForTheFolderAndConfirmRunsOneSyncAndThePin()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QVERIFY(!boolOf(c, "storageChosen"));
        QSignalSpy needed(&c, &Rust::OfflineController::folderChoiceNeeded);

        c.setPinned(Kind::Album, kAlbum, QStringLiteral("Album"), true);
        QCOMPARE(needed.count(), 1);
        QTest::qWait(300);
        QCOMPARE(server->hits(QStringLiteral("/rest/getAlbum")), 0);
        QVERIFY(!boolOf(c, "hasPins"));
        QVERIFY(!app.settings.offlineSettings().storageChosen);
        QCOMPARE(offline_sync_starts(), 0);

        const QString folder = m_data.filePath(QStringLiteral("chosen"));
        c.confirmFolder(folder);
        QVERIFY(boolOf(c, "storageChosen"));
        QCOMPARE(c.property("storageDirectory").toString(), folder);
        QVERIFY(app.settings.offlineSettings().storageChosen);
        QCOMPARE(app.settings.offlineSettings().storageDirectory, folder);
        QTRY_COMPARE_WITH_TIMEOUT(offline_sync_starts(), 1, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(offline_ready_files(), 3, kLongWait);
        QCOMPARE(offline_sync_starts(), 1);
        // The notice of the core for the pin does not open the dialog a second time.
        QTest::qWait(300);
        QCOMPARE(needed.count(), 1);
    }

    // 4.
    void cancelFolderChoiceDropsTheRequest()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;

        c.setPinned(Kind::Album, kAlbum, QStringLiteral("Album"), true);
        const int before = intOf(c, "revision");
        c.cancelFolderChoice();
        QVERIFY(intOf(c, "revision") > before);
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
        // The folder that is chosen later makes no pin for the dropped request.
        c.confirmFolder(m_data.filePath(QStringLiteral("chosen")));
        QTest::qWait(500);
        QVERIFY(!boolOf(c, "hasPins"));
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
    }

    // 5.
    void confirmFolderWithAFileGivesAMessageAndChangesNoSetting()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this, false);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QSignalSpy messages(&c, &Rust::OfflineController::message);

        const QString file = m_data.filePath(QStringLiteral("a-file"));
        QFile out(file);
        QVERIFY(out.open(QIODevice::WriteOnly));
        out.write("x");
        out.close();

        QVERIFY(!c.folderProblem(file).isEmpty());
        c.confirmFolder(file);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!messages.first().at(0).toString().isEmpty());
        QVERIFY(!boolOf(c, "storageChosen"));
        QVERIFY(!app.settings.offlineSettings().storageChosen);
        QVERIFY(app.settings.offlineSettings().storageDirectory.isEmpty());
        c.confirmFolder(QStringLiteral("relative/path"));
        QCOMPARE(messages.count(), 2);
        QVERIFY(!boolOf(c, "storageChosen"));
        QVERIFY(c.folderProblem(m_data.filePath(QStringLiteral("not-made-yet"))).isEmpty());
    }

    // 6.
    void aSongGoesFromNotPinnedThroughWaitingToReadyAndAFailedSongKeepsItsReason()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        const QString good = QStringLiteral("s0-0-0");
        const QString bad = QStringLiteral("s0-0-1");

        QCOMPARE(c.songState(good), ItemState::NotPinned);
        c.pause();
        c.setPinned(Kind::Song, good, QStringLiteral("Good"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(good), ItemState::Waiting, kLongWait);
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(good), ItemState::Ready, kLongWait);
        QVERIFY(c.stateText(ItemState::Ready, good) != c.stateText(ItemState::Waiting, good));

        server->failingSongs.insert(bad);
        c.setPinned(Kind::Song, bad, QStringLiteral("Bad"), true);
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(bad), ItemState::Failed, kLongWait);
        QVERIFY(c.stateText(ItemState::Failed, bad).contains(QStringLiteral("500")));
        // Without a reason the text is short, and a song that no pin needs has no state.
        QVERIFY(!c.stateText(ItemState::Failed).isEmpty());
        QVERIFY(c.stateText(ItemState::NotPinned).isEmpty());
        QCOMPARE(intOf(c, "failedCount"), 1);
        QCOMPARE(c.songState(QStringLiteral("s0-1-0")), ItemState::NotPinned);
    }

    // 7.
    void anAlbumIsReadyWhenAllSongsAreReadyAndAPlaylistPinDoesNotPinTheAlbum()
    {
        auto server = makeServer();
        QVERIFY(server);
        server->addPlaylist(QStringLiteral("pl-1"), QStringLiteral("Mix"), server->user, false, {QStringLiteral("s0-1-0"), QStringLiteral("s0-1-1")});
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;

        QCOMPARE(c.albumState(kAlbum), ItemState::NotPinned);
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), ItemState::Ready, kLongWait);
        QCOMPARE(c.albumState(kOtherAlbum), ItemState::NotPinned);

        QVERIFY(app.pinAndWait(Kind::Playlist, QStringLiteral("pl-1"), 5));
        QTRY_COMPARE_WITH_TIMEOUT(c.playlistState(QStringLiteral("pl-1")), ItemState::Ready, kLongWait);
        QCOMPARE(c.songState(QStringLiteral("s0-1-0")), ItemState::Ready);
        QCOMPARE(c.albumState(kOtherAlbum), ItemState::NotPinned);
        QVERIFY(!c.isPinned(Kind::Album, kOtherAlbum));
        QVERIFY(c.isPinned(Kind::Playlist, QStringLiteral("pl-1")));
    }

    // 8.
    void aSongWithAFileThatWaitsForANewQualityIsReady()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        const QString song = QStringLiteral("s0-0-0");
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(song), ItemState::Ready, kLongWait);

        c.pause();
        QSignalSpy messages(&c, &Rust::OfflineController::message);
        const int revision = intOf(c, "revision");
        c.setQuality(QStringLiteral("mp3"), 128);
        c.redownloadAll();
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(intOf(c, "waitingCount"), 3, kLongWait);
        // The revision went up with the new downloads (the object has no tick: it changes the revision in the same step as the counts).
        QVERIFY(intOf(c, "revision") > revision);
        QCOMPARE(c.songState(song), ItemState::Ready);
        QCOMPARE(c.albumState(kAlbum), ItemState::Ready);
    }

    // 9.
    void anUnpinWorksInOfflineModeAndAPinGivesTheGuardMessage()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);

        QVERIFY(app.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(app.session->offlineModeOf()->getOffline(), kLongWait);
        // The object takes the same update of the core, a moment later.
        QTest::qWait(200);
        QSignalSpy messages(&c, &Rust::OfflineController::message);
        c.setPinned(Kind::Album, kOtherAlbum, QStringLiteral("Other"), true);
        QCOMPARE(messages.count(), 1);
        QVERIFY(!messages.first().at(0).toString().isEmpty());
        QVERIFY(!c.isPinned(Kind::Album, kOtherAlbum));
        QCOMPARE(server->hits(QStringLiteral("/rest/getAlbum")), 1);

        c.setPinned(Kind::Album, kAlbum, QStringLiteral("Album"), false);
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
        QTRY_VERIFY_WITH_TIMEOUT(!boolOf(c, "hasPins"), kLongWait);
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));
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
        Rust::OfflineController &c = *app.controller;
        QCOMPARE(intOf(c, "batchTotal"), 0);
        QCOMPARE(c.property("progress").toDouble(), -1.0);

        int maxDone = 0;
        bool consistent = true;
        connect(&c, &Rust::OfflineController::batchChanged, this, [&]() {
            maxDone = qMax(maxDone, intOf(c, "batchDone"));
            consistent = consistent && intOf(c, "batchDone") <= intOf(c, "batchTotal") && c.property("progress").toDouble() <= 1.0;
        });

        c.pause();
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("A"), true);
        QTRY_COMPARE_WITH_TIMEOUT(intOf(c, "batchTotal"), 3, kLongWait);
        QCOMPARE(intOf(c, "batchDone"), 0);
        QVERIFY(c.property("progress").toDouble() >= 0);
        // A pin during the run raises the total.
        c.setPinned(Kind::Album, kOtherAlbum, QStringLiteral("B"), true);
        QTRY_COMPARE_WITH_TIMEOUT(intOf(c, "batchTotal"), 6, kLongWait);
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.property("progress").toDouble(), -1.0, kLongWait);
        QCOMPARE(intOf(c, "batchTotal"), 0);
        QCOMPARE(intOf(c, "batchDone"), 0);
        QCOMPARE(intOf(c, "readyCount"), 6);
        QVERIFY(maxDone > 0);
        QVERIFY(consistent);
        QVERIFY(!boolOf(c, "downloading"));
    }

    // 11.
    void theProblemFollowsTheStopReason()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QCOMPARE(static_cast<Problem>(c.property("problem").toInt()), Problem::NoProblem);

        offline_test_free_bytes(0);
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("A"), true);
        QTRY_COMPARE_WITH_TIMEOUT(static_cast<Problem>(c.property("problem").toInt()), Problem::DiskFull, kLongWait);
        QVERIFY(!c.property("problemText").toString().isEmpty());
        QVERIFY(boolOf(c, "buttonVisible"));

        offline_test_free_bytes(kPlentyOfSpace);
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(static_cast<Problem>(c.property("problem").toInt()), Problem::NoProblem, kLongWait);
        QVERIFY(c.property("problemText").toString().isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(intOf(c, "readyCount"), 3, kLongWait);
    }

    // 12.
    void theRevisionChangesAfterAPinAnUnpinAndAReadyFile()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QSignalSpy changes(&c, &Rust::OfflineController::revisionChanged);

        int revision = intOf(c, "revision");
        c.pause();
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("A"), true);
        QVERIFY(intOf(c, "revision") > revision);
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);
        revision = intOf(c, "revision");
        c.resume();
        QTRY_COMPARE_WITH_TIMEOUT(c.songState(QStringLiteral("s0-0-0")), ItemState::Ready, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(intOf(c, "readyCount"), 3, kLongWait);
        QVERIFY(intOf(c, "revision") > revision);
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), ItemState::Ready, kLongWait);

        revision = intOf(c, "revision");
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("A"), false);
        QVERIFY(intOf(c, "revision") > revision);
        QTRY_VERIFY_WITH_TIMEOUT(!boolOf(c, "hasPins"), kLongWait);
        QVERIFY(intOf(c, "revision") > revision + 1);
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
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);
        QCOMPARE(c.getPins()->rowCount(QModelIndex()), 1);

        app.session->signInAgain();
        app.session->connectToServer(QString(), second->url().toString(), second->user, second->password);
        app.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(app.session->getState(), Backend::BackendState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!app.session->getSyncing(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(!boolOf(c, "hasPins"), kLongWait);
        QCOMPARE(c.getPins()->rowCount(QModelIndex()), 0);
        QCOMPARE(c.songState(QStringLiteral("s0-0-0")), ItemState::NotPinned);
        QVERIFY(!c.isPinned(Kind::Album, kAlbum));

        app.session->signInAgain();
        app.session->connectToServer(QString(), first->url().toString(), first->user, first->password);
        app.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(app.session->getState(), Backend::BackendState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(boolOf(c, "hasPins"), kLongWait);
        QVERIFY(c.isPinned(Kind::Album, kAlbum));
        QCOMPARE(c.getPins()->rowCount(QModelIndex()), 1);
    }

    // 14.
    void setQualityWritesTheSettingAndIgnoresValuesThatAreNotAllowed()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QCOMPARE(c.property("format").toString(), QStringLiteral("original"));
        QCOMPARE(intOf(c, "bitRate"), 0);
        QCOMPARE(c.property("formats").toStringList(), (QStringList{QStringLiteral("original"), QStringLiteral("mp3"), QStringLiteral("opus"), QStringLiteral("aac")}));
        QCOMPARE(c.property("bitRates").value<QList<int>>(), OfflineQuality::allowedBitRates());

        QSignalSpy changed(&c, &Rust::OfflineController::qualityChanged);
        c.setQuality(QStringLiteral("opus"), 96);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("opus@96"));
        QCOMPARE(c.property("format").toString(), QStringLiteral("opus"));
        QCOMPARE(intOf(c, "bitRate"), 96);
        QCOMPARE(changed.count(), 1);
        // The folder and the choice stay.
        QVERIFY(app.settings.offlineSettings().storageChosen);

        c.setQuality(QStringLiteral("opus"), 100);
        c.setQuality(QStringLiteral("flac"), 96);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("opus@96"));
        QCOMPARE(changed.count(), 1);

        c.setQuality(QStringLiteral("original"), 0);
        QCOMPARE(app.settings.offlineSettings().quality.key(), QStringLiteral("original"));
        QCOMPARE(c.property("format").toString(), QStringLiteral("original"));
        QCOMPARE(changed.count(), 2);
    }

    // 15.
    void redownloadAllWithNoFileOfAnotherQualityGivesTheAlreadyMessage()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QSignalSpy messages(&c, &Rust::OfflineController::message);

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
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kAlbum), ItemState::Ready, kLongWait);
        QAbstractListModel &model = *c.getPins();
        QCOMPARE(model.rowCount(), 1);
        const QHash<int, QByteArray> roles = model.roleNames();

        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
        QSignalSpy layouts(&model, &QAbstractItemModel::layoutChanged);
        QSignalSpy changes(&model, &QAbstractItemModel::dataChanged);

        c.pause();
        c.setPinned(Kind::Album, kOtherAlbum, QStringLiteral("B"), true);
        QTRY_COMPARE_WITH_TIMEOUT(model.rowCount(), 2, kLongWait);
        QCOMPARE(inserted.count(), 1);
        QCOMPARE(resets.count(), 0);
        QCOMPARE(layouts.count(), 0);
        QCOMPARE(removed.count(), 0);
        const auto rowOf = [&model, &roles](const QString &id) {
            for (int row = 0; row < model.rowCount(); ++row) {
                if (model.data(model.index(row, 0), roles.key("itemId")).toString() == id) {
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
        QTRY_COMPARE_WITH_TIMEOUT(c.albumState(kOtherAlbum), ItemState::Ready, kLongWait);
        QVERIFY(!changes.isEmpty());
        for (const QList<QVariant> &arguments : changes) {
            QCOMPARE(arguments.at(0).value<QModelIndex>().row(), otherRow);
            QCOMPARE(arguments.at(1).value<QModelIndex>().row(), otherRow);
        }
        QCOMPARE(model.data(model.index(otherRow, 0), roles.key("playableCount")).toInt(), 3);
        QCOMPARE(model.data(model.index(otherRow, 0), roles.key("itemState")).toInt(), int(ItemState::Ready));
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
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));

        QSignalSpy finished(&c, &Rust::OfflineController::moveFinished);
        const QString target = m_data.filePath(QStringLiteral("moved"));
        c.changeFolder(target);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QCOMPARE(finished.first().at(0).toBool(), true);
        QCOMPARE(finished.first().at(1).toBool(), false);
        QCOMPARE(finished.first().at(2).toString(), QString());
        QTRY_COMPARE_WITH_TIMEOUT(c.property("storageDirectory").toString(), target, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(!boolOf(c, "moving"), kLongWait);
        QVERIFY(QFileInfo::exists(target));
        QTRY_COMPARE_WITH_TIMEOUT(offline_ready_files(), 3, kLongWait);

        finished.clear();
        c.changeFolder(target + QStringLiteral("/inside"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QCOMPARE(finished.first().at(0).toBool(), false);
        QCOMPARE(finished.first().at(1).toBool(), false);
        QCOMPARE(finished.first().at(2).toString(), offlineMoveErrorText(StorageMoveError::Nested));
        QCOMPARE(c.property("storageDirectory").toString(), target);
        QVERIFY(!boolOf(c, "moving"));
    }

    // The lists of the library read again after a change of the files, only in offline mode.
    void theLibraryListsReadAgainAfterAChangeOfTheFilesOnlyInOfflineMode()
    {
        auto server = makeServer();
        QVERIFY(server);
        App app(this);
        app.connectToServer(*server);
        Rust::OfflineController &c = *app.controller;
        QVERIFY(app.pinAndWait(Kind::Album, kAlbum, 3));
        QVERIFY(app.pinAndWait(Kind::Album, kOtherAlbum, 6));
        QTRY_COMPARE_WITH_TIMEOUT(c.getPins()->rowCount(QModelIndex()), 2, kLongWait);
        QTest::qWait(1500);

        // Online, the lists do not depend on the files.
        QSignalSpy changed(app.session->libraryOf(), &Rust::LibraryService::libraryChanged);
        c.setPinned(Kind::Album, kAlbum, QStringLiteral("A"), false);
        QTRY_COMPARE_WITH_TIMEOUT(c.getPins()->rowCount(QModelIndex()), 1, kLongWait);
        QTest::qWait(1500);
        QCOMPARE(changed.count(), 0);

        // Offline, they do.
        QVERIFY(app.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(app.session->offlineModeOf()->getOffline(), kLongWait);
        QTest::qWait(500);
        changed.clear();
        c.setPinned(Kind::Album, kOtherAlbum, QStringLiteral("B"), false);
        QTRY_VERIFY_WITH_TIMEOUT(changed.count() >= 1, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(c.getPins()->rowCount(QModelIndex()), 0, kLongWait);
    }

    /// The Rust object has the contract of the C++ class (OfflineController.json: the properties, the methods, the signals, and the enums).
    void theContractOfOfflineControllerStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/OfflineController.json"));
        QVERIFY(file.open(QIODevice::ReadOnly));
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText =
            QJsonDocument(Testing::dumpContract(Rust::OfflineController::staticMetaObject, &OfflineControllerEnums::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    /// The list of the pins has the roles of the C++ class (OfflinePinsModel.json).
    void theContractOfOfflinePinsModelStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/OfflinePinsModel.json"));
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        Rust::OfflinePinsModel model;
        QCOMPARE(Testing::dumpRoles(model), golden.value(QStringLiteral("roles")).toObject());
        const QJsonObject contract = Testing::dumpContract(Rust::OfflinePinsModel::staticMetaObject);
        QCOMPARE(contract.value(QStringLiteral("properties")), golden.value(QStringLiteral("properties")));
        QCOMPARE(contract.value(QStringLiteral("methods")), golden.value(QStringLiteral("methods")));
        QCOMPARE(contract.value(QStringLiteral("signals")), golden.value(QStringLiteral("signals")));
    }
};

QTEST_GUILESS_MAIN(TestOfflineControllerRs)
#include "tst_offlinecontroller_rs.moc"
