// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_offlineglue.cpp to the Rust objects. The C++ test checks the class OfflineBinding (the wiring of the
// offline manager to the session and the settings) and the cover provider. In the Rust program the core does the wiring, and the object
// OfflineController gives the stored settings to the core. So the cases check the same behaviour through the Rust object OfflineController,
// the image provider of the shim (src/ui/shim/coverprovider.h), and the Rust lyrics object. The core runs on the fake server. The case names
// are the names of tst_offlineglue.cpp.
//
// DIFFERENCES FROM tst_offlineglue.cpp (see the report of the slice):
//  - The object reads the stored settings at the start and after its own commands only. The second half of
//    theStoredSettingsReachTheManagerAndFollowChanges changes the quality through the object, and not through the settings.
//  - The quality of the downloader is not readable from the object. The case asks the core for a new download: the answer says whether
//    the files have the quality of the settings.
//  - withoutAServerNothingRuns reads the list of the pins and the files on the disk. The state "no server" of the downloader is not given
//    to the object.
//  - The C++ manager was idle after the lyrics of its files. The core gives no signal for the lyrics, so storedLyricsAreUsedThroughTheLyricsService
//    waits for the requests of the lyrics.
//  - The pin in thePinsSyncAfterTheSyncOfTheLibraryAndOnlyWithAFolder goes through the object. Before the choice of the folder the core
//    holds the pin, and the object shows the dialog of the folder (the C++ manager stored the pin and said that the folder is missing).
#include "flutterplay_desktop/src/cover.cxx.h"
#include "flutterplay_desktop/src/lyrics.cxxqt.h"
#include "flutterplay_desktop/src/offline.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "offlineapp.h"
#include "testing/fakenavidrome.h"
#include "ui/shim/coverprovider.h"
#include "ui/shim/recordsdata.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int kLongWait = 30'000;
} // namespace

class TestOfflineGlueRs : public QObject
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

    /// Ask the provider for a cover and wait for the answer. An empty size is a cover that no source could give.
    static QSize cover(CoverArtProvider &provider, const QString &id, int side)
    {
        QQuickImageResponse *response = provider.requestImageResponse(id, QSize(side, side));
        QSignalSpy finished(response, &QQuickImageResponse::finished);
        QSize size;
        if (finished.wait(kLongWait) || finished.count() > 0) {
            if (QQuickTextureFactory *factory = response->textureFactory()) {
                size = factory->textureSize();
                delete factory;
            }
        }
        response->deleteLater();
        return size;
    }

    static std::unique_ptr<FakeNavidrome> makeServer()
    {
        auto server = std::make_unique<FakeNavidrome>(1, 1, 2);
        server->serveSongFiles = true;
        if (!server->start()) {
            return nullptr;
        }
        return server;
    }

    const QString kCoverId = QStringLiteral("al-al0-0");

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
        QVERIFY(m_config.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("flutterplayrc")));
        lyrics_lrclib_address(::rust::Str(""));
    }

    void cleanup()
    {
        stop_test_app();
    }

    void theStoredSettingsReachTheManagerAndFollowChanges()
    {
        auto server = makeServer();
        QVERIFY(server);
        const QString root = m_data.filePath(QStringLiteral("files"));
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(root, QStringLiteral("mp3@128"), true));
        app.connectToServer(*server);
        auto &c = *app.controller;
        QCOMPARE(c.property("storageDirectory").toString(), root);
        QCOMPARE(c.property("format").toString(), QStringLiteral("mp3"));
        QCOMPARE(c.property("bitRate").toInt(), 128);
        QVERIFY(c.property("storageChosen").toBool());
        // The core got the quality and the folder at the start: the first sync ran, and a pin downloads in the quality of the settings.
        QTRY_COMPARE_WITH_TIMEOUT(offline_sync_starts(), 1, kLongWait);
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));
        QSignalSpy messages(&c, &Rust::OfflineController::message);
        c.redownloadAll();
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, kLongWait);
        QCOMPARE(messages.last().at(0).toString(), QStringLiteral("All songs have this quality already."));

        // A new quality reaches the core: the files of the old quality are queued again.
        c.setQuality(QStringLiteral("original"), 0);
        QCOMPARE(app.settings.offlineQualityKey(), QStringLiteral("original"));
        c.redownloadAll();
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 2, kLongWait);
        QCOMPARE(messages.last().at(0).toString(), QStringLiteral("2 songs are queued for a new download."));
    }

    void aNewFolderOfTheManagerIsStoredInTheSettings()
    {
        auto server = makeServer();
        QVERIFY(server);
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        app.connectToServer(*server);
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));

        const QString target = m_data.filePath(QStringLiteral("moved"));
        QSignalSpy finished(app.controller.get(), &Rust::OfflineController::moveFinished);
        app.controller->changeFolder(target);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, kLongWait);
        QVERIFY(finished.first().at(0).toBool());
        QTRY_COMPARE_WITH_TIMEOUT(app.settings.offlineStorageDirectory(), target, kLongWait);
        QVERIFY(app.settings.offlineStorageChosen());
        QCOMPARE(app.controller->property("storageDirectory").toString(), target);
    }

    void withoutAServerNothingRuns()
    {
        auto server = makeServer();
        QVERIFY(server);
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        app.connectToServer(*server);
        auto &c = *app.controller;
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));
        QTRY_VERIFY_WITH_TIMEOUT(c.property("hasPins").toBool(), kLongWait);

        app.session->forgetServer();
        QTRY_VERIFY_WITH_TIMEOUT(!c.property("hasPins").toBool(), kLongWait);
        QCOMPARE(c.getPins()->rowCount(QModelIndex()), 0);
        QVERIFY(!c.property("downloading").toBool());
        QCOMPARE(c.property("waitingCount").toInt(), 0);
        // The library of the server is gone, so no file of the offline cache is known.
        QCOMPARE(offline_ready_files(), -1);
    }

    void thePinsSyncAfterTheSyncOfTheLibraryAndOnlyWithAFolder()
    {
        for (const bool chosen : {true, false}) {
            stop_test_app();
            QDir(m_data.path()).removeRecursively();
            QFile::remove(m_config.filePath(QStringLiteral("flutterplayrc")));
            auto server = makeServer();
            QVERIFY(server);
            OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), chosen));
            app.connectToServer(*server);
            if (chosen) {
                QTRY_COMPARE_WITH_TIMEOUT(offline_sync_starts(), 1, kLongWait);
            } else {
                QTest::qWait(500);
                QCOMPARE(offline_sync_starts(), 0);
                // The pin waits for the folder, and nothing is downloaded. The object asks for the folder.
                QSignalSpy needed(app.controller.get(), &Rust::OfflineController::folderChoiceNeeded);
                app.controller->setPinned(Rust::OfflineController::OfflineControllerKind::Song, QStringLiteral("s0-0-0"), QStringLiteral("One"), true);
                QCOMPARE(needed.count(), 1);
                QTest::qWait(300);
                QVERIFY(server->streamCalls.isEmpty());
                QCOMPARE(offline_sync_starts(), 0);
            }
        }
    }

    void anOfflineCoverCausesNoRequestAndWorksWithoutTheServer()
    {
        auto server = makeServer();
        QVERIFY(server);
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        app.connectToServer(*server);
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));
        const QString file = QString::fromStdString(std::string(Cover::cover_offline_path(::rust::Str(kCoverId.toUtf8().constData()))));
        QVERIFY(QFileInfo::exists(file));

        // The server answers, and no request is made. Every size gets the file.
        CoverArtProvider provider;
        server->clearHits();
        for (const int side : {64, 256, 512, 1024}) {
            QVERIFY2(cover(provider, kCoverId, side).isValid(), qPrintable(QString::number(side)));
        }
        QCOMPARE(server->hits(QStringLiteral("/rest/getCoverArt")), 0);

        // The server is stopped: the cover still shows.
        server->http().stop();
        QVERIFY(cover(provider, kCoverId, 128).isValid());
        // A cover that the cache does not have needs the server, and there is none.
        QVERIFY(!cover(provider, QStringLiteral("other-cover"), 128).isValid());
    }

    void aMissingOfflineCoverFileFallsBackToTheCacheAndTheServer()
    {
        auto server = makeServer();
        QVERIFY(server);
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true));
        app.connectToServer(*server);
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));
        const QString file = QString::fromStdString(std::string(Cover::cover_offline_path(::rust::Str(kCoverId.toUtf8().constData()))));
        QVERIFY(QFileInfo::exists(file));
        QVERIFY(QFile::remove(file));
        server->clearHits();

        CoverArtProvider provider;
        QVERIFY(cover(provider, kCoverId, 128).isValid());
        QCOMPARE(server->hits(QStringLiteral("/rest/getCoverArt")), 1);
        // The second request comes from the cover cache.
        QVERIFY(cover(provider, kCoverId, 128).isValid());
        QCOMPARE(server->hits(QStringLiteral("/rest/getCoverArt")), 1);

        // A file that is not an image gives the same fallback.
        QFile broken(file);
        QVERIFY(broken.open(QIODevice::WriteOnly));
        broken.write("not an image");
        broken.close();
        QVERIFY(cover(provider, kCoverId, 128).isValid());
    }

    void withoutAChosenFolderTheCoversComeFromTheServer()
    {
        auto server = makeServer();
        QVERIFY(server);
        OfflineApp app(dirs(), std::nullopt);
        app.connectToServer(*server);
        QVERIFY(std::string(Cover::cover_offline_path(::rust::Str(kCoverId.toUtf8().constData()))).empty());
        server->clearHits();
        CoverArtProvider provider;
        QVERIFY(cover(provider, kCoverId, 64).isValid());
        QCOMPARE(server->hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    void storedLyricsAreUsedThroughTheLyricsService()
    {
        auto server = makeServer();
        QVERIFY(server);
        server->lyrics.insert(QStringLiteral("s0-0-1"), {false, 0, {{0, QStringLiteral("stored line")}}});
        OfflineApp app(dirs(), OfflineSettingsSpec::fromStored(m_data.filePath(QStringLiteral("files")), QStringLiteral("original"), true), true);
        app.connectToServer(*server);
        QVERIFY(app.pinAndWait(Rust::OfflineController::OfflineControllerKind::Album, QStringLiteral("al0-0"), 2));

        // The downloader stores the lyrics of a song after its file. The C++ manager was idle only after that step. The core gives no
        // signal for it, so the test waits for the request of the lyrics of each song.
        QTRY_VERIFY_WITH_TIMEOUT(server->hits(QStringLiteral("/rest/getLyricsBySongId")) >= 2, kLongWait);
        QTest::qWait(300);

        // The server cannot be reached. The stored lyrics answer.
        server->http().stop();
        Song song;
        song.id = QStringLiteral("s0-0-1");
        song.title = song.id;
        song.albumId = QStringLiteral("al0-0");
        song.durationMs = 200'000;
        app.lyrics->setActive(true);
        app.playback->playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(app.lyrics->property("hasLyrics").toBool(), kLongWait);
        auto *lines = app.lyrics->property("lines").value<QAbstractItemModel *>();
        QVERIFY(lines);
        QCOMPARE(lines->rowCount(), 1);
        constexpr int kTextRole = 257;
        QCOMPARE(lines->index(0, 0).data(kTextRole).toString(), QStringLiteral("stored line"));
    }
};

QTEST_MAIN(TestOfflineGlueRs)
#include "tst_offlineglue.moc"
