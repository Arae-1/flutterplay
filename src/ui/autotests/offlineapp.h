// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The objects of the offline tests of the Rust program: the Rust backend with the core on the fake server, the Rust object
// OfflineController, and the C++ settings with the store that gives them to the object. The tests include this header.

#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/offline.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/offlinesettingsstore.h"

#include <QDir>
#include <QString>
#include <QTest>

#include <memory>
#include <optional>
#include <string>

namespace Araeplay::Testing
{
/// The free space that the downloads see in the tests.
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
constexpr int kOfflineWait = 30'000;

struct OfflineApp {
    /// The folders of the test and its wallet.
    struct Dirs {
        QString data;
        QString cache;
        QString config;
        ::rust::Box<TestWallet> *wallet;
    };

    /// "stored" is the offline setting before the objects start. No value is a first run: no folder is chosen.
    /// With "withPlayback" the app has the Rust playback object and the Rust lyrics object too.
    OfflineApp(const Dirs &dirs, const std::optional<OfflineSettings> &stored = std::nullopt, bool withPlayback = false)
        : settings(KSharedConfig::openConfig(QDir(dirs.config).filePath(QStringLiteral("araeplayrc")), KConfig::SimpleConfig))
        , store(&settings)
    {
        stop_test_app();
        offline_test_hooks(true, 100);
        offline_test_free_bytes(kPlentyOfSpace);
        const std::string data = dirs.data.toStdString();
        const std::string cache = dirs.cache.toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), **dirs.wallet);
        if (stored) {
            settings.setOfflineSettings(*stored);
        }
        session = std::make_unique<Backend>();
        session->start();
        if (withPlayback) {
            playback = std::make_unique<Rust::Playback>();
            lyrics = std::make_unique<Rust::LyricsController>();
        }
        controller = std::make_unique<Rust::OfflineController>();
        controller->setSettingsStore(&store);
    }

    ~OfflineApp()
    {
        controller.reset();
        lyrics.reset();
        playback.reset();
        session.reset();
        stop_test_app();
    }

    void connectToServer(FakeNavidrome &server)
    {
        session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(session->getState(), Backend::BackendState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session->getSyncing(), kOfflineWait);
    }

    /// Pin and wait until all files of the pin are on the disk.
    bool pinAndWait(Rust::OfflineController::OfflineControllerKind kind, const QString &id, int expectedFiles)
    {
        controller->setPinned(kind, id, id, true);
        return QTest::qWaitFor(
            [&]() {
                return offline_ready_files() == expectedFiles && controller->property("waitingCount").toInt() == 0;
            },
            kOfflineWait);
    }

    AppSettings settings;
    OfflineSettingsStore store;
    std::unique_ptr<Backend> session;
    std::unique_ptr<Rust::Playback> playback;
    std::unique_ptr<Rust::LyricsController> lyrics;
    std::unique_ptr<Rust::OfflineController> controller;
};
} // namespace Araeplay::Testing
