// SPDX-License-Identifier: GPL-3.0-or-later
#if ARAEPLAY_UI_RUST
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
#else
#include "integration/credentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appshortcuts.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/closetotray.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/discordcontroller.h"
#include "ui/glue/dynamictheme.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/groupnotifier.h"
#include "ui/glue/kdenotificationsender.h"
#include "ui/glue/kdeshortcutregistry.h"
#include "ui/glue/kdetrayitem.h"
#include "ui/glue/listeningstats.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/mpris.h"
#include "ui/glue/mprisexporter.h"
#include "ui/glue/notifier.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/offlinecontroller.h"
#include "ui/glue/playback.h"
#include "ui/glue/playlists.h"
#include "ui/glue/radiostations.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/glue/sleeptimer.h"
#include "ui/glue/trayicon.h"
#include "ui/glue/visualisercontroller.h"
#include "ui/glue/windowstate.h"
#include "ui/qmltypes.h"
#endif

#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QApplication>
#if !ARAEPLAY_UI_RUST
#include <QDBusConnection>
#include <QStandardPaths>
#endif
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
#if ARAEPLAY_UI_RUST
#include <string>
#endif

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

#if ARAEPLAY_UI_RUST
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
#else
    Araeplay::KeychainCredentialStore credentials;
    Araeplay::Session session(QStandardPaths::writableLocation(QStandardPaths::AppDataLocation),
                              QStandardPaths::writableLocation(QStandardPaths::CacheLocation),
                              &credentials);
    SessionForeign::instance = &session;

    Araeplay::OfflineManager offline(session.transport());
    Araeplay::Playback playback(&session);
    playback.setOfflineCache(&offline);
    QString playerError;
    if (!playback.initialize({}, &playerError)) {
        std::fprintf(stderr, "%s\n", qPrintable(i18nc("@info", "The audio player cannot start: %1", playerError)));
        return 1;
    }
    PlaybackForeign::instance = &playback;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &playback, &Araeplay::Playback::shutdown);

    Araeplay::Search search(&session);
    SearchForeign::instance = &search;

    Araeplay::Annotations annotations(&session, &playback, &search);
    AnnotationsForeign::instance = &annotations;

    Araeplay::Playlists playlists(&session, &playback);
    PlaylistsForeign::instance = &playlists;

    Araeplay::Bookmarks bookmarks(&session, &playback);
    BookmarksForeign::instance = &bookmarks;

    Araeplay::RadioStations radioStations(&session, &playback);
    RadioForeign::instance = &radioStations;

    Araeplay::ListeningStats listeningStats(&session);
    ListeningStatsForeign::instance = &listeningStats;

    Araeplay::Scrobbler scrobbler(&session, &playback);
    ScrobblerForeign::instance = &scrobbler;
    // After the playback: its shutdown can end a play that counts.
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &scrobbler, &Araeplay::Scrobbler::shutdown);

    Araeplay::LyricsController lyrics(&session, &playback);
    LyricsForeign::instance = &lyrics;

    Araeplay::AppSettings settings(KSharedConfig::openConfig());
    AppSettingsForeign::instance = &settings;
    settings.bindPlayback(playback.controller());
    settings.bindEqualizer(playback.equalizer());
    settings.bindReplayGain(playback.replayGain());
    settings.bindStreaming(&playback);
    settings.bindQueue(&playback);
    settings.bindGroup(playback.group());
    settings.bindScrobbler(&scrobbler);
    settings.bindLyrics(&lyrics);

    Araeplay::DynamicTheme dynamicTheme(&session, playback.controller(), &settings);
    DynamicThemeForeign::instance = &dynamicTheme;

    // Off by default: the object makes no connection to Discord until the user turns it on.
    Araeplay::DiscordController discord(playback.controller(), KSharedConfig::openConfig());
    discord.bindSession(&session);
    DiscordForeign::instance = &discord;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &discord, &Araeplay::DiscordController::shutdown);

    // Off by default: the player has no measurement filter and no timer runs until the user turns the visualiser on and the bar shows it.
    Araeplay::VisualiserController visualiser(playback.player(), playback.controller(), KSharedConfig::openConfig());
    VisualiserForeign::instance = &visualiser;

    Araeplay::OfflineBinding offlineBinding(&session, &offline, lyrics.service(), &settings);
    Araeplay::OfflineController offlineController(&session, &offline, &settings);
    OfflineForeign::instance = &offlineController;

    // The tray icon shows the state of the playback. The QML needs the object for the option "Close to tray".
    Araeplay::TrayIcon tray(std::make_unique<Araeplay::KdeTrayItem>(kAppIconName), playback.controller());
    TrayIconForeign::instance = &tray;

    // The global shortcuts have no keys until the user assigns them in the shortcut settings of the desktop.
    Araeplay::GlobalShortcuts shortcuts(std::make_unique<Araeplay::KdeShortcutRegistry>(), playback.controller());
    GlobalShortcutsForeign::instance = &shortcuts;

    Araeplay::AppShortcuts appShortcuts(KSharedConfig::openConfig());
    AppShortcutsForeign::instance = &appShortcuts;

    // Notifications for new songs and for errors. No notification for a song while the user works in a window of the application.
    Araeplay::WindowActivity windowActivity;
    Araeplay::Notifier notifier(&playback,
                                &session,
                                &annotations,
                                &settings,
                                &windowActivity,
                                std::make_unique<Araeplay::KdeNotificationSender>());

    // The events of a group: a message in the window while a window is active, else a notification.
    Araeplay::GroupNotifier groupNotifier(playback.group(), &settings, &windowActivity, std::make_unique<Araeplay::KdeNotificationSender>());
    GroupNotifierForeign::instance = &groupNotifier;

    // Not stored: the timer ends with the application. The shortcut "Sleep Timer" cancels a timer or starts one.
    Araeplay::SleepTimer sleepTimer(&playback);
    SleepTimerForeign::instance = &sleepTimer;
    QObject::connect(&shortcuts, &Araeplay::GlobalShortcuts::sleepTimerRequested, &sleepTimer, &Araeplay::SleepTimer::toggle);
#endif

    QQmlApplicationEngine engine;
#if ARAEPLAY_UI_RUST
    engine.addImageProvider(QStringLiteral("cover"), new Araeplay::CoverArtProvider);
#else
    engine.addImageProvider(QStringLiteral("cover"), new Araeplay::CoverArtImageProvider(&session));
#endif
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
#if ARAEPLAY_UI_RUST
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
#else
    Araeplay::Mpris mpris(&playback, &session);
    Araeplay::MprisExporter mprisExporter(&mpris, QDBusConnection::sessionBus());
    QString mprisError;
    if (!mprisExporter.start(&mprisError)) {
        qWarning().noquote() << "The player runs without MPRIS:" << mprisError;
    }
    QObject::connect(&mpris, &Araeplay::Mpris::quitRequested, &playback, &Araeplay::Playback::requestQuit);

    std::unique_ptr<Araeplay::CloseToTray> closeToTray;
    if (mainWindow) {
        tray.setWindow(mainWindow);
        shortcuts.setWindow(mainWindow);
        closeToTray = std::make_unique<Araeplay::CloseToTray>(mainWindow, &settings, &tray, [&playback] { return playback.quitNeedsConfirmation(); });
        QObject::connect(closeToTray.get(), &Araeplay::CloseToTray::quitRequested, &playback, &Araeplay::Playback::requestQuit, Qt::QueuedConnection);
        QObject::connect(&mpris, &Araeplay::Mpris::raiseRequested, &tray, &Araeplay::TrayIcon::showWindow);
        QObject::connect(&tray, &Araeplay::TrayIcon::settingsRequested, mainWindow, [mainWindow]() {
            QMetaObject::invokeMethod(mainWindow, "openSettings", Q_ARG(QString, QString()));
        });
    }
    QObject::connect(&tray, &Araeplay::TrayIcon::quitRequested, &playback, &Araeplay::Playback::requestQuit);

    session.start();
#endif
    return app.exec();
}
