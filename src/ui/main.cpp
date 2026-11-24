// SPDX-License-Identifier: GPL-3.0-or-later
#include "araeplay_desktop/src/app_entry.cxx.h"
#include "araeplay_desktop/src/mpris_link.cxxqt.h"
#include "araeplay_desktop/src/notifier.cxxqt.h"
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
#include <QQmlApplicationEngine>
#ifdef ARAEPLAY_BENCH
#include <QQmlComponent>
#include <QVariantMap>
#endif
#include <QQuickStyle>
#include <QWindow>

#include <clocale>
#include <cstdio>
#include <memory>
#include <string>

namespace
{
/// The name of the icon of the application in the icon theme. The tray shows the same icon as the window.
const QString kAppIconName = QStringLiteral("multimedia-audio-player");
} // namespace

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    KLocalizedString::setApplicationDomain("araeplay");

    KAboutData aboutData(QStringLiteral("araeplay"),
                         i18nc("@title", "araeplay"),
                         QStringLiteral(ARAEPLAY_VERSION),
                         i18nc("@info", "Music player for Navidrome"),
                         KAboutLicense::GPL_V3,
                         i18nc("@info:credit", "© araeplay contributors"));
    aboutData.addAuthor(i18nc("@info:credit", "araeplay contributors"),
                        i18nc("@info:credit", "Developer"),
                        QStringLiteral("arae@local"));
    aboutData.setDesktopFileName(QStringLiteral("local.arae.araeplay"));
    KAboutData::setApplicationData(aboutData);
    QApplication::setWindowIcon(QIcon::fromTheme(kAppIconName));

    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    }

    // mpv needs the numeric locale "C". Qt sets the locale of the environment when the application starts.
    std::setlocale(LC_NUMERIC, "C");

    // Prepare the Rust core before the QObjects start.
    const rust::String entryError = Araeplay::AppEntry::prepare();
    if (!entryError.empty()) {
        std::fprintf(stderr, "%s\n", std::string(entryError).c_str());
        return 1;
    }

    Araeplay::Backend backend;
    BackendForeign::instance = &backend;

    Araeplay::Rust::Playback rustPlayback;
    PlaybackRustForeign::instance = &rustPlayback;

    Araeplay::Rust::Search rustSearch;
    SearchRustForeign::instance = &rustSearch;

    Araeplay::Rust::Annotations rustAnnotations;
    AnnotationsRustForeign::instance = &rustAnnotations;

    Araeplay::Rust::Playlists rustPlaylists;
    PlaylistsRustForeign::instance = &rustPlaylists;

    Araeplay::Rust::Bookmarks rustBookmarks;
    BookmarksRustForeign::instance = &rustBookmarks;

    Araeplay::Rust::RadioStations rustRadio;
    RadioRustForeign::instance = &rustRadio;

    Araeplay::Rust::ListeningStats rustListeningStats;
    ListeningStatsRustForeign::instance = &rustListeningStats;

    Araeplay::Rust::Scrobbler rustScrobbler;
    ScrobblerRustForeign::instance = &rustScrobbler;

    Araeplay::Rust::LyricsController rustLyrics;
    LyricsRustForeign::instance = &rustLyrics;

    Araeplay::Rust::AppSettings rustSettings;
    rustSettings.load();
    rustSettings.bindCore();
    rustSettings.bindPlayback(&rustPlayback);
    rustSettings.bindLyrics(&rustLyrics);
    rustSettings.bindScrobbler(&rustScrobbler);
    QObject::connect(&rustPlayback, &QObject::destroyed, &rustSettings, &Araeplay::Rust::AppSettings::unbindPlayback);
    QObject::connect(&rustLyrics, &QObject::destroyed, &rustSettings, &Araeplay::Rust::AppSettings::unbindLyrics);
    QObject::connect(&rustScrobbler, &QObject::destroyed, &rustSettings, &Araeplay::Rust::AppSettings::unbindScrobbler);
    AppSettingsRustForeign::instance = &rustSettings;
    QObject::connect(&rustPlayback, &Araeplay::Rust::Playback::restoreQueueChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setRestoreQueue(rustPlayback.restoreQueueValue());
    });
    QObject::connect(&rustPlayback, &Araeplay::Rust::Playback::queueWriteIntervalChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setQueueWriteInterval(rustPlayback.queueWriteIntervalValue());
    });
    QObject::connect(&rustPlayback, &Araeplay::Rust::Playback::maxStreamBitRateChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setMaxStreamBitRate(rustPlayback.maxStreamBitRateValue());
    });
    QObject::connect(&rustPlayback, &Araeplay::Rust::Playback::crossfadeSecondsChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.setCrossfadeSeconds(rustPlayback.crossfadeSecondsValue());
    });
    QObject::connect(rustPlayback.getEqualizer(), &Araeplay::Rust::Equalizer::presetsChanged, &rustSettings, [&rustSettings, &rustPlayback]() {
        rustSettings.syncEqualizerPresets(rustPlayback.getEqualizer());
    });
    QObject::connect(&rustLyrics, &Araeplay::Rust::LyricsController::lookupOnLrclibChanged, &rustSettings, [&rustSettings, &rustLyrics]() {
        rustSettings.setLookupOnLrclib(rustLyrics.lookupOnLrclibValue());
    });

    Araeplay::Rust::GroupText rustGroupText;
    GroupTextRustForeign::instance = &rustGroupText;

    Araeplay::Rust::DynamicTheme rustTheme;
    DynamicThemeRustForeign::instance = &rustTheme;
    rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::dynamicThemeChanged, &rustTheme, [&rustTheme, &rustSettings]() {
        rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    });
    // The theme takes its cover from the song of the controller, at once, as the C++ theme does.
    rustTheme.followController(rustPlayback.getController());
    QObject::connect(rustPlayback.getController(), &Araeplay::Rust::PlaybackController::currentSongInfoChanged, &rustTheme, [&rustTheme, &rustPlayback]() {
        rustTheme.followController(rustPlayback.getController());
    });

    // Off by default: the object makes no connection to Discord until the user turns it on.
    auto *rustDiscord = Araeplay::Shim::makeDiscordController(KSharedConfig::openConfig(), QCoreApplication::instance());
    DiscordRustForeign::instance = rustDiscord;

    // Off by default: the visualiser runs no measurement filter until the user turns it on and shows it.
    VisualiserRustForeign::instance = Araeplay::Shim::makeVisualiserController(KSharedConfig::openConfig(), QCoreApplication::instance());

    Araeplay::Shim::RustOfflineSettingsStore rustOfflineStore(&rustSettings);
    Araeplay::Rust::OfflineController rustOffline;
    rustOffline.setSettingsStore(&rustOfflineStore);
    OfflineRustForeign::instance = &rustOffline;

    Araeplay::Rust::TrayIcon rustTray;
    if (!rustTray.start()) {
        qWarning().noquote() << "The player runs without a system tray:" << rustTray.errorMessage();
    }
    TrayRustForeign::instance = &rustTray;
    rustTray.bindController(rustPlayback.getController());

    Araeplay::Rust::GlobalShortcuts rustShortcuts;
    if (!rustShortcuts.start()) {
        qWarning().noquote() << "The service for global shortcuts is not available. The application runs without global shortcuts:"
                             << rustShortcuts.errorMessage();
    } else if (!rustShortcuts.isAvailable()) {
        qInfo() << "The service for global shortcuts is not available. The application runs without global shortcuts.";
    }
    GlobalShortcutsRustForeign::instance = &rustShortcuts;
    rustShortcuts.bindController(rustPlayback.getController());

    AppShortcutsRustForeign::instance = Araeplay::Shim::makeAppShortcuts(KSharedConfig::openConfig(), QCoreApplication::instance());

    // Notifications for new songs and errors.
    Araeplay::Rust::Notifier rustNotifier;
    if (!rustNotifier.start()) {
        qWarning().noquote() << "The player runs without desktop notifications:" << rustNotifier.errorMessage();
    }
    rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::notifyOnSongChangeChanged, &rustNotifier, [&rustSettings, &rustNotifier]() {
        rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    });

    // Group events show a message in an active window, or a notification.
    Araeplay::Rust::GroupNotifier rustGroupNotifier;
    if (!rustGroupNotifier.start()) {
        qWarning().noquote() << "The player runs without group desktop notifications:" << rustGroupNotifier.errorMessage();
    }
    rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::notifyGroupEventsChanged, &rustGroupNotifier, [&rustSettings, &rustGroupNotifier]() {
        rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    });
    GroupNotifierRustForeign::instance = &rustGroupNotifier;
    // The group needs the notifier and the offline mode. It uses them at once.
    rustPlayback.getGroup()->linkGroupNotifier(&rustGroupNotifier);
    rustPlayback.getGroup()->linkOfflineMode(backend.offlineModeOf());
    rustPlayback.linkOfflineMode(backend.offlineModeOf());
    rustBookmarks.linkOfflineMode(backend.offlineModeOf());
    rustRadio.linkOfflineMode(backend.offlineModeOf());

    Araeplay::Rust::SleepTimer rustSleepTimer;
    SleepTimerRustForeign::instance = &rustSleepTimer;
    QObject::connect(&rustShortcuts, &Araeplay::Rust::GlobalShortcuts::sleepTimerRequested, &rustSleepTimer, [&rustSleepTimer]() {
        rustSleepTimer.toggle();
    });

    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustScrobbler, &Araeplay::Rust::Scrobbler::shutdown);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, rustDiscord, &Araeplay::Rust::DiscordController::shutdown);
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustSettings, &Araeplay::Rust::AppSettings::shutdown);
    // Stop the Rust core last so that queued plays and queue writes flush cleanly.
    QObject::connect(&app, &QCoreApplication::aboutToQuit, []() {
        Araeplay::AppEntry::shutdown();
    });

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("cover"), new Araeplay::CoverArtProvider);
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
    engine.loadFromModule("local.arae.araeplay.app", "Main");

    // The application has one main window. It is the only root object.
    QWindow *mainWindow = nullptr;
    for (QObject *root : engine.rootObjects()) {
        if (auto *window = qobject_cast<QWindow *>(root)) {
            mainWindow = window;
        }
    }

#ifdef ARAEPLAY_BENCH
    if (mainWindow && !qEnvironmentVariableIsEmpty("ARAEPLAY_BENCH_SCRIPT")) {
        if (qEnvironmentVariableIsEmpty("QML_XHR_ALLOW_FILE_READ")) {
            qputenv("QML_XHR_ALLOW_FILE_READ", "1");
        }
        QQmlComponent benchComponent(&engine, QStringLiteral("local.arae.araeplay.app"), QStringLiteral("BenchHook"));
        if (benchComponent.isError()) {
            std::fprintf(stderr, "Failed to load BenchHook: %s\n", qPrintable(benchComponent.errorString()));
            return 1;
        }
        QObject *benchHook = benchComponent.createWithInitialProperties(
            QVariantMap{
                {QStringLiteral("window"), QVariant::fromValue(mainWindow)},
                {QStringLiteral("scriptPath"), qEnvironmentVariable("ARAEPLAY_BENCH_SCRIPT")},
            });
        if (!benchHook || benchComponent.isError()) {
            std::fprintf(stderr, "Failed to create BenchHook: %s\n", qPrintable(benchComponent.errorString()));
            return 1;
        }
        benchHook->setParent(mainWindow);
    }
#endif

    // The media player interface for the desktop. When the bus or the name is not available, the player runs without it.
    Araeplay::Rust::MprisLink rustMpris;
    if (!rustMpris.start()) {
        qWarning().noquote() << "The player runs without MPRIS:" << rustMpris.errorMessage();
    }
    QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::quitRequested, &rustPlayback, &Araeplay::Rust::Playback::requestQuit);

    std::unique_ptr<Araeplay::Shim::CloseToTray> closeToTray;
    if (mainWindow) {
        rustTray.setWindow(mainWindow);
        rustShortcuts.setWindow(mainWindow);
        closeToTray = std::make_unique<Araeplay::Shim::CloseToTray>(mainWindow, &rustSettings, &rustTray, [&rustPlayback] {
            return rustPlayback.getGroup() && rustPlayback.getGroup()->isHost();
        });
        QObject::connect(closeToTray.get(),
                         &Araeplay::Shim::CloseToTray::quitRequested,
                         &rustPlayback,
                         &Araeplay::Rust::Playback::requestQuit,
                         Qt::QueuedConnection);
        QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::raiseRequested, &rustTray, &Araeplay::Rust::TrayIcon::showWindow);
        QObject::connect(&rustTray, &Araeplay::Rust::TrayIcon::settingsRequested, mainWindow, [mainWindow]() {
            QMetaObject::invokeMethod(mainWindow, "openSettings", Q_ARG(QString, QString()));
        });
    }
    QObject::connect(&rustTray, &Araeplay::Rust::TrayIcon::quitRequested, &rustPlayback, &Araeplay::Rust::Playback::requestQuit);

    backend.start();
    return app.exec();
}
