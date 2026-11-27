// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The objects of the offline tests of the Rust program: the Rust backend with the core on the fake server, the Rust object
// OfflineController, and the Rust settings with the shim store that gives them to the object. The tests include this header.

#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/lyrics.cxxqt.h"
#include "flutterplay_desktop/src/offline.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "ui/shim/rustofflinesettingsstore.h"

#include <QDir>
#include <QString>
#include <QStringList>
#include <QTest>
#include <QUrl>
#include <QUrlQuery>

#include <memory>
#include <optional>
#include <string>

namespace Flutterplay::Testing
{
/// The free space that the downloads see in the tests.
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
constexpr int kOfflineWait = 30'000;

/// Stored offline settings values for a test fixture.
struct OfflineSettingsSpec {
    QString storageDirectory;
    QString qualityKey = QStringLiteral("original");
    bool storageChosen = false;

    static OfflineSettingsSpec fromStored(const QString &directory, const QString &quality, bool chosen)
    {
        return {directory, quality, chosen};
    }
};

/// The URL that the scripted player plays now. Empty when nothing plays.
inline QString currentUrl()
{
    return QString::fromStdString(std::string(scripted_current_url()));
}

/// The URLs that the scripted player got since the last clear, in order (the load and the next file of each song).
inline QStringList loggedUrls()
{
    QStringList urls;
    const auto log = scripted_url_log();
    for (const auto &url : log) {
        urls.append(QString::fromUtf8(url.data(), static_cast<qsizetype>(url.size())));
    }
    return urls;
}

/// The path of a file URL or of a plain path. A URL of the server stays as it is.
inline QString localPathOf(const QString &url)
{
    const QUrl parsed(url);
    return parsed.isLocalFile() ? parsed.toLocalFile() : url;
}

/// True when the URL is the stream of the server.
inline bool isStreamUrl(const QString &url)
{
    return QUrl(url).path() == QLatin1String("/rest/stream");
}

/// The song ids of the stream URLs of the log, in order.
inline QStringList streamedIds()
{
    QStringList ids;
    for (const QString &url : loggedUrls()) {
        if (isStreamUrl(url)) {
            ids.append(QUrlQuery(QUrl(url)).queryItemValue(QStringLiteral("id")));
        }
    }
    return ids;
}

/// The path of the file of a song in the index of the offline cache (the folder of the cache is "root"). Empty when the index has none.
inline QString offlineFileOf(const QString &root, const QString &songId)
{
    const QByteArray folder = root.toUtf8();
    const QByteArray id = songId.toUtf8();
    return QString::fromStdString(std::string(offline_song_path(::rust::Str(folder.constData()), ::rust::Str(id.constData()))));
}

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
    OfflineApp(const Dirs &dirs, const std::optional<OfflineSettingsSpec> &stored = std::nullopt, bool withPlayback = false)
        : store(&settings)
    {
        stop_test_app();
        offline_test_hooks(true, 100);
        offline_test_free_bytes(kPlentyOfSpace);
        const std::string data = dirs.data.toStdString();
        const std::string cache = dirs.cache.toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), **dirs.wallet);
        settings.setConfigPath(QDir(dirs.config).filePath(QStringLiteral("flutterplayrc")));
        settings.load();
        if (stored) {
            settings.setOfflineSettings(stored->storageDirectory, stored->qualityKey, stored->storageChosen);
        }
        session = std::make_unique<Backend>();
        session->start();
        settings.bindCore();
        if (withPlayback) {
            playback = std::make_unique<Rust::Playback>();
            playback->linkOfflineMode(session->offlineModeOf());
            playback->getGroup()->linkOfflineMode(session->offlineModeOf());
            settings.bindPlayback(playback.get());
            lyrics = std::make_unique<Rust::LyricsController>();
        }
        controller = std::make_unique<Rust::OfflineController>();
        controller->setSettingsStore(&store);
    }

    ~OfflineApp()
    {
        settings.unbindPlayback();
        settings.shutdown();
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

    Rust::AppSettings settings;
    Shim::RustOfflineSettingsStore store;
    std::unique_ptr<Backend> session;
    std::unique_ptr<Rust::Playback> playback;
    std::unique_ptr<Rust::LyricsController> lyrics;
    std::unique_ptr<Rust::OfflineController> controller;
};
} // namespace Flutterplay::Testing
