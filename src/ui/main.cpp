// SPDX-License-Identifier: GPL-3.0-or-later
#include "flutterplay_desktop/src/app_entry.cxx.h"
#include "flutterplay_desktop/src/mpris_link.cxxqt.h"
#include "flutterplay_desktop/src/notifier.cxxqt.h"
#include "ui/qmltypes.h"
#include "ui/shim/closetotray.h"
#include "ui/shim/coverprovider.h"
#include "ui/shim/discordparts.h"
#include "ui/shim/grouptexts.h"
#include "ui/shim/rustofflinesettingsstore.h"
#include "ui/shim/shortcutparts.h"
#include "ui/shim/visualiserparts.h"

#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QApplication>
#include <QIcon>
#include <QPixmapCache>
#include <QQmlApplicationEngine>
#ifdef FLUTTERPLAY_BENCH
#include <QQmlComponent>
#include <QVariantMap>
#endif
#include <QQuickStyle>
#include <QWindow>

#ifdef __GLIBC__
#include <malloc.h>
#endif
#include <clocale>
#include <cstdio>
#include <memory>
#include <string>

namespace
{
/// The name of the icon of the application in the icon theme. The tray shows the same icon as the window.
const QString kAppIconName = QStringLiteral("local.arae.flutterplay");
} // namespace

int main(int argc, char *argv[])
{
#ifdef __GLIBC__
    // Cap glibc malloc arenas before Qt or worker threads start so freed heap does not stay pinned in many arenas.
    mallopt(M_ARENA_MAX, 2);
#endif
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    QPixmapCache::setCacheLimit(8 * 1024);
    KLocalizedString::setApplicationDomain("flutterplay");

    KAboutData aboutData(QStringLiteral("flutterplay"),
                         i18nc("@title", "Flutterplay"),
                         QStringLiteral(FLUTTERPLAY_VERSION),
                         i18nc("@info", "Music player for Navidrome"),
                         KAboutLicense::GPL_V3,
                         i18nc("@info:credit", "© Flutterplay contributors"));
    aboutData.addAuthor(i18nc("@info:credit", "Flutterplay contributors"),
                        i18nc("@info:credit", "Developer"),
                        QStringLiteral("arae@local"));
    aboutData.setDesktopFileName(QStringLiteral("local.arae.flutterplay"));
    KAboutData::setApplicationData(aboutData);
    QApplication::setWindowIcon(QIcon::fromTheme(kAppIconName));

    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    }

    // mpv needs the numeric locale "C". Qt sets the locale of the environment when the application starts.
    std::setlocale(LC_NUMERIC, "C");

    // Prepare the Rust core before the QObjects start.
    const rust::String entryError = Flutterplay::AppEntry::prepare();
    if (!entryError.empty()) {
        std::fprintf(stderr, "%s\n", std::string(entryError).c_str());
        return 1;
    }

    Flutterplay::Backend backend;
    BackendForeign::instance = &backend;

    Flutterplay::Rust::Playback rustPlayback;
    PlaybackRustForeign::instance = &rustPlayback;

    Flutterplay::Rust::Search rustSearch;
    SearchRustForeign::instance = &rustSearch;

    Flutterplay::Rust::Annotations rustAnnotations;
    AnnotationsRustForeign::instance = &rustAnnotations;

    Flutterplay::Rust::Playlists rustPlaylists;
    PlaylistsRustForeign::instance = &rustPlaylists;

    Flutterplay::Rust::Bookmarks rustBookmarks;
    BookmarksRustForeign::instance = &rustBookmarks;

    Flutterplay::Rust::RadioStations rustRadio;
    RadioRustForeign::instance = &rustRadio;

    Flutterplay::Rust::ListeningStats rustListeningStats;
    ListeningStatsRustForeign::instance = &rustListeningStats;

    Flutterplay::Rust::Scrobbler rustScrobbler;
    ScrobblerRustForeign::instance = &rustScrobbler;

    Flutterplay::Rust::LyricsController rustLyrics;
    LyricsRustForeign::instance = &rustLyrics;

    Flutterplay::Rust::AppSettings rustSettings;
    rustSettings.load();
    rustSettings.bindCore();
    rustSettings.bindPlayback(&rustPlayback);
    rustSettings.bindLyrics(&rustLyrics);
    rustSettings.bindScrobbler(&rustScrobbler);
    QObject::connect(&rustPlayback, &QObject::destroyed, &rustSettings, &Flutterplay::Rust::AppSettings::unbindPlayback);
    QObject::connect(&rustLyrics, &QObject::destroyed, &rustSettings, &Flutterplay::Rust::AppSettings::unbindLyrics);
    QObject::connect(&rustScrobbler, &QObject::destroyed, &rustSettings, &Flutterplay::Rust::AppSettings::unbindScrobbler);
    AppSettingsRustForeign::instance = &rustSettings;
    QObject::connect(&rustPlayback, &Flutterplay::Rust::Playback::restoreQueueChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setRestoreQueue(rustPlayback.restoreQueueValue());
    });
    QObject::connect(&rustPlayback, &Flutterplay::Rust::Playback::queueWriteIntervalChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setQueueWriteInterval(rustPlayback.queueWriteIntervalValue());
    });
    QObject::connect(&rustPlayback, &Flutterplay::Rust::Playback::maxStreamBitRateChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setMaxStreamBitRate(rustPlayback.maxStreamBitRateValue());
    });
    QObject::connect(&rustPlayback, &Flutterplay::Rust::Playback::crossfadeSecondsChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setCrossfadeSeconds(rustPlayback.crossfadeSecondsValue());
    });
    QObject::connect(rustPlayback.getEqualizer(), &Flutterplay::Rust::Equalizer::presetsChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.syncEqualizerPresets(rustPlayback.getEqualizer());
    });
    QObject::connect(&rustLyrics, &Flutterplay::Rust::LyricsController::lookupOnLrclibChanged, &rustSettings, [&rustSettings, &rustLyrics]() {
        rustSettings.setLookupOnLrclib(rustLyrics.lookupOnLrclibValue());
    });

    Flutterplay::Rust::GroupText rustGroupText;
    GroupTextRustForeign::instance = &rustGroupText;

    Flutterplay::Rust::DynamicTheme rustTheme;
    DynamicThemeRustForeign::instance = &rustTheme;
    rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::dynamicThemeChanged, &rustTheme, [&rustTheme, &rustSettings]() {
        rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    });
    // The theme takes its cover from the song of the controller, at once, as the C++ theme does.
    rustTheme.followController(rustPlayback.getController());
    QObject::connect(rustPlayback.getController(), &Flutterplay::Rust::PlaybackController::currentSongInfoChanged, &rustTheme, [&rustTheme, &rustPlayback]() {
        rustTheme.followController(rustPlayback.getController());
    });

    // Off by default: the object makes no connection to Discord until the user turns it on.
    auto *rustDiscord = Flutterplay::Shim::makeDiscordController(KSharedConfig::openConfig(), QCoreApplication::instance());
    DiscordRustForeign::instance = rustDiscord;

    // Off by default: the visualiser runs no measurement filter until the user turns it on and shows it.
    VisualiserRustForeign::instance = Flutterplay::Shim::makeVisualiserController(KSharedConfig::openConfig(), QCoreApplication::instance());

    Flutterplay::Shim::RustOfflineSettingsStore rustOfflineStore(&rustSettings);
    Flutterplay::Rust::OfflineController rustOffline;
    rustOffline.setSettingsStore(&rustOfflineStore);
    OfflineRustForeign::instance = &rustOffline;

    Flutterplay::Rust::TrayIcon rustTray;
    TrayRustForeign::instance = &rustTray;

    Flutterplay::Rust::GlobalShortcuts rustShortcuts;
    GlobalShortcutsRustForeign::instance = &rustShortcuts;

    AppShortcutsRustForeign::instance = Flutterplay::Shim::makeAppShortcuts(KSharedConfig::openConfig(), QCoreApplication::instance());

    // Notifications for new songs and errors.
    Flutterplay::Rust::Notifier rustNotifier;

    // Group events show a message in an active window, or a notification.
    Flutterplay::Rust::GroupNotifier rustGroupNotifier;
    GroupNotifierRustForeign::instance = &rustGroupNotifier;
    // The group needs the notifier and the offline mode. It uses them at once.
    rustPlayback.getGroup()->linkGroupNotifier(&rustGroupNotifier);
    rustPlayback.getGroup()->linkOfflineMode(backend.offlineModeOf());
    rustPlayback.linkOfflineMode(backend.offlineModeOf());
    rustBookmarks.linkOfflineMode(backend.offlineModeOf());
    rustRadio.linkOfflineMode(backend.offlineModeOf());

    // Start the core runtime before the desktop integration services so they reuse its Tokio runtime
    // instead of creating separate fallback runtimes.
    backend.start();

    if (!rustTray.start()) {
        qWarning().noquote() << "The player runs without a system tray:" << rustTray.errorMessage();
    }
    rustTray.bindController(rustPlayback.getController());

    if (!rustShortcuts.start()) {
        qWarning().noquote() << "The service for global shortcuts is not available. The application runs without global shortcuts:"
                             << rustShortcuts.errorMessage();
    } else if (!rustShortcuts.isAvailable()) {
        qInfo() << "The service for global shortcuts is not available. The application runs without global shortcuts.";
    }
    rustShortcuts.bindController(rustPlayback.getController());

    if (!rustNotifier.start()) {
        qWarning().noquote() << "The player runs without desktop notifications:" << rustNotifier.errorMessage();
    }
    rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::notifyOnSongChangeChanged, &rustNotifier, [&rustSettings, &rustNotifier]() {
        rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    });

    if (!rustGroupNotifier.start()) {
        qWarning().noquote() << "The player runs without group desktop notifications:" << rustGroupNotifier.errorMessage();
    }
    rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::notifyGroupEventsChanged, &rustGroupNotifier, [&rustSettings, &rustGroupNotifier]() {
        rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    });

    Flutterplay::Rust::SleepTimer rustSleepTimer;
    SleepTimerRustForeign::instance = &rustSleepTimer;
    QObject::connect(&rustShortcuts, &Flutterplay::Rust::GlobalShortcuts::sleepTimerRequested, &rustSleepTimer, [&rustSleepTimer]() {
        rustSleepTimer.toggle();
    });

    Flutterplay::Rust::HttpApiLink rustHttpApi;
    HttpApiRustForeign::instance = &rustHttpApi;
    auto configureHttpApi = [&rustHttpApi, &rustSettings]() {
        rustHttpApi.configure(rustSettings.httpApiEnabledValue(),
                              rustSettings.httpApiLanValue(),
                              rustSettings.httpApiPortValue(),
                              rustSettings.httpApiCorsEnabledValue(),
                              rustSettings.httpApiTokenValue());
    };
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::httpApiEnabledChanged, &rustHttpApi, configureHttpApi);
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::httpApiLanChanged, &rustHttpApi, configureHttpApi);
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::httpApiPortChanged, &rustHttpApi, configureHttpApi);
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::httpApiCorsEnabledChanged, &rustHttpApi, configureHttpApi);
    QObject::connect(&rustSettings, &Flutterplay::Rust::AppSettings::httpApiTokenChanged, &rustHttpApi, configureHttpApi);

    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustHttpApi, &Flutterplay::Rust::HttpApiLink::shutdown);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustScrobbler, &Flutterplay::Rust::Scrobbler::shutdown);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, rustDiscord, &Flutterplay::Rust::DiscordController::shutdown);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustSettings, &Flutterplay::Rust::AppSettings::shutdown);
    // Stop the Rust core last so that queued plays and queue writes flush cleanly.
    QObject::connect(&app, &QCoreApplication::aboutToQuit, []() {
        Flutterplay::AppEntry::shutdown();
    });

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("cover"), new Flutterplay::CoverArtProvider);
    KLocalization::setupLocalizedContext(&engine);
    // A QML error at load time ends the program with an error code and the message of the engine.
    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() {
            QCoreApplication::exit(-1);
        },
        Qt::QueuedConnection);
    engine.loadFromModule("local.arae.flutterplay.app", "Main");
#ifdef __GLIBC__
    // Return temporary QML parsing and compilation heap pages to the OS after initial window load.
    malloc_trim(0);
#endif

    // The application has one main window. It is the only root object.
    QWindow *mainWindow = nullptr;
    for (QObject *root : engine.rootObjects()) {
        if (auto *window = qobject_cast<QWindow *>(root)) {
            mainWindow = window;
        }
    }

#ifdef FLUTTERPLAY_BENCH
    if (mainWindow && !qEnvironmentVariableIsEmpty("FLUTTERPLAY_BENCH_SCRIPT")) {
        if (qEnvironmentVariableIsEmpty("QML_XHR_ALLOW_FILE_READ")) {
            qputenv("QML_XHR_ALLOW_FILE_READ", "1");
        }
        QQmlComponent benchComponent(&engine, QStringLiteral("local.arae.flutterplay.app"), QStringLiteral("BenchHook"));
        if (benchComponent.isError()) {
            std::fprintf(stderr, "Failed to load BenchHook: %s\n", qPrintable(benchComponent.errorString()));
            return 1;
        }
        QObject *benchHook = benchComponent.createWithInitialProperties(
            QVariantMap{
                {QStringLiteral("window"), QVariant::fromValue(mainWindow)},
                {QStringLiteral("scriptPath"), qEnvironmentVariable("FLUTTERPLAY_BENCH_SCRIPT")},
            });
        if (!benchHook || benchComponent.isError()) {
            std::fprintf(stderr, "Failed to create BenchHook: %s\n", qPrintable(benchComponent.errorString()));
            return 1;
        }
        benchHook->setParent(mainWindow);
    }
#endif

    // The media player interface for the desktop. When the bus or the name is not available, the player runs without it.
    Flutterplay::Rust::MprisLink rustMpris;
    if (!rustMpris.start()) {
        qWarning().noquote() << "The player runs without MPRIS:" << rustMpris.errorMessage();
    }
    QObject::connect(&rustMpris, &Flutterplay::Rust::MprisLink::quitRequested, &rustPlayback, &Flutterplay::Rust::Playback::requestQuit);

    std::unique_ptr<Flutterplay::Shim::CloseToTray> closeToTray;
    if (mainWindow) {
        rustTray.setWindow(mainWindow);
        rustShortcuts.setWindow(mainWindow);
        closeToTray = std::make_unique<Flutterplay::Shim::CloseToTray>(mainWindow, &rustSettings, &rustTray, [&rustPlayback] {
            return rustPlayback.getGroup() && rustPlayback.getGroup()->isHost();
        });
        QObject::connect(closeToTray.get(),
                         &Flutterplay::Shim::CloseToTray::quitRequested,
                         &rustPlayback,
                         &Flutterplay::Rust::Playback::requestQuit,
                         Qt::QueuedConnection);
        QObject::connect(&rustMpris, &Flutterplay::Rust::MprisLink::raiseRequested, &rustTray, &Flutterplay::Rust::TrayIcon::showWindow);
        QObject::connect(&rustTray, &Flutterplay::Rust::TrayIcon::settingsRequested, mainWindow, [mainWindow]() {
            QMetaObject::invokeMethod(mainWindow, "openSettings", Q_ARG(QString, QString()));
        });
    }
    QObject::connect(&rustTray, &Flutterplay::Rust::TrayIcon::quitRequested, &rustPlayback, &Flutterplay::Rust::Playback::requestQuit);

    rustHttpApi.start();
    configureHttpApi();
    return app.exec();
}
