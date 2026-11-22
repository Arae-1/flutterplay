// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/credentialstore.h"
#if ARAEPLAY_UI_RUST
#include "araeplay_desktop/src/app_entry.cxx.h"
#include "araeplay_desktop/src/global_shortcuts.cxxqt.h"
#include "araeplay_desktop/src/mpris_link.cxxqt.h"
#include "araeplay_desktop/src/notifier.cxxqt.h"
#include "araeplay_desktop/src/tray.cxxqt.h"
#include "ui/shim/closetotray.h"
#endif
#include "ui/glue/annotations.h"
#include "ui/glue/appshortcuts.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/closetotray.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/discordcontroller.h"
#include "ui/glue/visualisercontroller.h"
#include "ui/glue/dynamictheme.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/kdeshortcutregistry.h"
#include "ui/glue/groupnotifier.h"
#include "ui/glue/listeningstats.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/kdenotificationsender.h"
#include "ui/glue/kdetrayitem.h"
#include "ui/glue/mpris.h"
#include "ui/glue/mprisexporter.h"
#include "ui/glue/notifier.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/offlinesettingsstore.h"
#include "ui/glue/offlinecontroller.h"
#include "ui/glue/playback.h"
#include "ui/glue/playlists.h"
#include "ui/glue/radiostations.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/glue/sleeptimer.h"
#include "ui/glue/trayicon.h"
#include "ui/glue/windowstate.h"
#include "ui/qmltypes.h"
#include "ui/shim/discordparts.h"
#include "ui/shim/rustofflinesettingsstore.h"
#include "ui/shim/shortcutparts.h"
#include "ui/shim/visualiserparts.h"

#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>

#include <QApplication>
#include <QDBusConnection>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QStandardPaths>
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

    Araeplay::KeychainCredentialStore credentials;
    Araeplay::Session session(QStandardPaths::writableLocation(QStandardPaths::AppDataLocation),
                              QStandardPaths::writableLocation(QStandardPaths::CacheLocation),
                              &credentials);
    SessionForeign::instance = &session;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
    // S8: the Rust Backend is the QML singleton "Backend". The platform of the Rust core waits until backend.start(). The C++ session stays
    // for the C++ glue that is not ported yet. It does not start: the Rust core opens the databases of the application.
    const rust::String entryError = Araeplay::AppEntry::prepare();
    if (!entryError.empty()) {
        std::fprintf(stderr, "%s\n", std::string(entryError).c_str());
        return 1;
    }
    Araeplay::Backend backend;
    BackendForeign::instance = &backend;
    // The core writes the play queue and the plays that wait before the program ends.
    QObject::connect(&app, &QCoreApplication::aboutToQuit, []() {
        Araeplay::AppEntry::shutdown();
    });
#endif

    // mpv needs the numeric locale "C". Qt sets the locale of the environment when the application starts.
    std::setlocale(LC_NUMERIC, "C");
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
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACK)
    // S13 part 3a: the Rust playback object is the QML singleton "Player". The C++ playback object above stays for the C++ glue.
    Araeplay::Rust::Playback rustPlayback;
    PlaybackRustForeign::instance = &rustPlayback;
#endif

    Araeplay::Search search(&session);
    SearchForeign::instance = &search;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SEARCH)
    // S10: the Rust search object is the QML singleton "Search". The C++ object above stays for the C++ glue.
    Araeplay::Rust::Search rustSearch;
    SearchRustForeign::instance = &rustSearch;
#endif

    Araeplay::Annotations annotations(&session, &playback, &search);
    AnnotationsForeign::instance = &annotations;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ANNOTATIONS)
    // S15: the Rust annotations object is the QML singleton "Annotations". The C++ object above stays for the C++ glue.
    Araeplay::Rust::Annotations rustAnnotations;
    AnnotationsRustForeign::instance = &rustAnnotations;
#endif

    Araeplay::Playlists playlists(&session, &playback);
    PlaylistsForeign::instance = &playlists;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYLISTS)
    // S15: the Rust playlists object is the QML singleton "Playlists". The C++ object above stays for the C++ glue.
    Araeplay::Rust::Playlists rustPlaylists;
    PlaylistsRustForeign::instance = &rustPlaylists;
#endif

    Araeplay::Bookmarks bookmarks(&session, &playback);
    BookmarksForeign::instance = &bookmarks;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_BOOKMARKS)
    // S15: the Rust bookmarks object is the QML singleton "Bookmarks". The C++ object above stays for the C++ glue.
    Araeplay::Rust::Bookmarks rustBookmarks;
    BookmarksRustForeign::instance = &rustBookmarks;
#endif

    Araeplay::RadioStations radioStations(&session, &playback);
    RadioForeign::instance = &radioStations;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_RADIO)
    // S16: the Rust radio object is the QML singleton "Radio". The C++ object above stays for the C++ glue.
    Araeplay::Rust::RadioStations rustRadio;
    RadioRustForeign::instance = &rustRadio;
#endif

    Araeplay::ListeningStats listeningStats(&session);
    ListeningStatsForeign::instance = &listeningStats;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LISTENINGSTATS)
    // S10: the Rust statistics object is the QML singleton "ListeningStats". The C++ object above stays for the C++ glue.
    Araeplay::Rust::ListeningStats rustListeningStats;
    ListeningStatsRustForeign::instance = &rustListeningStats;
#endif

    Araeplay::Scrobbler scrobbler(&session, &playback);
    ScrobblerForeign::instance = &scrobbler;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SCROBBLER)
    // S16: the Rust scrobbler is the QML singleton "Scrobbler". The C++ object above stays for the C++ glue.
    Araeplay::Rust::Scrobbler rustScrobbler;
    ScrobblerRustForeign::instance = &rustScrobbler;
#endif
    // After the playback: its shutdown can end a play that counts.
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &scrobbler, &Araeplay::Scrobbler::shutdown);

    Araeplay::LyricsController lyrics(&session, &playback);
    LyricsForeign::instance = &lyrics;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LYRICS)
    // S17: the Rust lyrics object is the QML singleton "Lyrics". The C++ object above stays for the settings and the offline files.
    Araeplay::Rust::LyricsController rustLyrics;
    LyricsRustForeign::instance = &rustLyrics;
#endif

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
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSETTINGS)
    // S11: the Rust AppSettings is the QML singleton "AppSettings". The C++ settings above stay for the C++ glue.
    Araeplay::Rust::AppSettings rustSettings;
    rustSettings.load();
    rustSettings.bindCore();
    rustSettings.bindPlayback(&rustPlayback);
    rustSettings.bindLyrics(&rustLyrics);
    QObject::connect(&rustPlayback, &QObject::destroyed, &rustSettings, &Araeplay::Rust::AppSettings::unbindPlayback);
    QObject::connect(&rustLyrics, &QObject::destroyed, &rustSettings, &Araeplay::Rust::AppSettings::unbindLyrics);
    AppSettingsRustForeign::instance = &rustSettings;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &rustSettings, &Araeplay::Rust::AppSettings::shutdown);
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
#endif
    Araeplay::DynamicTheme dynamicTheme(&session, playback.controller(), &settings);
    DynamicThemeForeign::instance = &dynamicTheme;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPTEXT)
    // S24: the Rust texts of the group are the QML singleton "GroupText".
    Araeplay::Rust::GroupText rustGroupText;
    GroupTextRustForeign::instance = &rustGroupText;
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DYNAMICTHEME)
    // S17: the Rust dynamic theme is the QML singleton "DynamicTheme".
    Araeplay::Rust::DynamicTheme rustTheme;
    DynamicThemeRustForeign::instance = &rustTheme;
#if defined(ARAEPLAY_RUST_APPSETTINGS)
    rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::dynamicThemeChanged, &rustTheme, [&rustTheme, &rustSettings]() {
        rustTheme.setDynamicThemeOption(rustSettings.dynamicThemeValue());
    });
#else
    rustTheme.setDynamicThemeOption(settings.dynamicTheme());
    QObject::connect(&settings, &Araeplay::AppSettings::dynamicThemeChanged, &rustTheme, [&rustTheme, &settings]() {
        rustTheme.setDynamicThemeOption(settings.dynamicTheme());
    });
#endif
#endif
    // Off by default: the object makes no connection to Discord until the user turns it on.
    Araeplay::DiscordController discord(playback.controller(), KSharedConfig::openConfig());
    discord.bindSession(&session);
    DiscordForeign::instance = &discord;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &discord, &Araeplay::DiscordController::shutdown);
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DISCORD)
    // S27: the Rust Discord controller is the QML singleton "Discord". The C++ object above stays for the C++ glue.
    auto *rustDiscord = Araeplay::Shim::makeDiscordController(KSharedConfig::openConfig(), QCoreApplication::instance());
    DiscordRustForeign::instance = rustDiscord;
    QObject::connect(&app, &QCoreApplication::aboutToQuit, rustDiscord, &Araeplay::Rust::DiscordController::shutdown);
#endif
    // Off by default: the player has no measurement filter and no timer runs until the user turns the visualiser on and the bar shows it.
    Araeplay::VisualiserController visualiser(playback.player(), playback.controller(), KSharedConfig::openConfig());
    VisualiserForeign::instance = &visualiser;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISER)
    // S28: the Rust visualiser is the QML singleton "Visualiser". The C++ object above stays for the C++ glue. It is never shown, so its
    // measurement filter stays off.
    VisualiserRustForeign::instance = Araeplay::Shim::makeVisualiserController(KSharedConfig::openConfig(), QCoreApplication::instance());
#endif
    Araeplay::OfflineBinding offlineBinding(&session, &offline, lyrics.service(), &settings);
    Araeplay::OfflineController offlineController(&session, &offline, &settings);
    OfflineForeign::instance = &offlineController;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINE)
    // S25: the Rust offline object is the QML singleton "Offline". The C++ object above stays for the C++ glue.
#if defined(ARAEPLAY_RUST_APPSETTINGS)
    Araeplay::Shim::RustOfflineSettingsStore rustOfflineStore(&rustSettings);
#else
    Araeplay::OfflineSettingsStore rustOfflineStore(&settings);
#endif
    Araeplay::Rust::OfflineController rustOffline;
    rustOffline.setSettingsStore(&rustOfflineStore);
    OfflineRustForeign::instance = &rustOffline;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_TRAYICON)
    // S19: the Rust tray icon is the QML singleton "Tray".
    Araeplay::Rust::TrayIcon rustTray;
    if (!rustTray.start()) {
        qWarning().noquote() << "The player runs without a system tray:" << rustTray.errorMessage();
    }
    TrayRustForeign::instance = &rustTray;
#else
    // The tray icon shows the state of the playback. The QML needs the object for the option "Close to tray".
    Araeplay::TrayIcon tray(std::make_unique<Araeplay::KdeTrayItem>(kAppIconName), playback.controller());
    TrayIconForeign::instance = &tray;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
    // S20: the Rust global shortcuts object is the QML singleton "Shortcuts".
    Araeplay::Rust::GlobalShortcuts rustShortcuts;
    if (!rustShortcuts.start()) {
        qWarning().noquote() << "The service for global shortcuts is not available. The application runs without global shortcuts:"
                             << rustShortcuts.errorMessage();
    } else if (!rustShortcuts.isAvailable()) {
        qInfo() << "The service for global shortcuts is not available. The application runs without global shortcuts.";
    }
    GlobalShortcutsRustForeign::instance = &rustShortcuts;
#else
    // The global shortcuts have no keys until the user assigns them in the shortcut settings of the desktop.
    Araeplay::GlobalShortcuts shortcuts(std::make_unique<Araeplay::KdeShortcutRegistry>(), playback.controller());
    GlobalShortcutsForeign::instance = &shortcuts;
#endif

    Araeplay::AppShortcuts appShortcuts(KSharedConfig::openConfig());
    AppShortcutsForeign::instance = &appShortcuts;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSHORTCUTS)
    // S11: the Rust AppShortcuts is the QML singleton. The C++ class above stays for the C++ glue until its consumers are ported.
    AppShortcutsRustForeign::instance = Araeplay::Shim::makeAppShortcuts(KSharedConfig::openConfig(), QCoreApplication::instance());
#endif

    // Notifications for new songs and for errors. No notification for a song while the user works in a window of the application.
    Araeplay::WindowActivity windowActivity;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
    // S18: the Rust Notifier reads core updates and sends notifications over D-Bus.
    Araeplay::Rust::Notifier rustNotifier;
    if (!rustNotifier.start()) {
        qWarning().noquote() << "The player runs without desktop notifications:" << rustNotifier.errorMessage();
    }
#if defined(ARAEPLAY_RUST_APPSETTINGS)
    rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::notifyOnSongChangeChanged, &rustNotifier, [&rustSettings, &rustNotifier]() {
        rustNotifier.setNotifyOnSongChange(rustSettings.notifyOnSongChangeValue());
    });
#else
    rustNotifier.setNotifyOnSongChange(settings.notifyOnSongChange());
    QObject::connect(&settings, &Araeplay::AppSettings::notifyOnSongChangeChanged, &rustNotifier, [&settings, &rustNotifier]() {
        rustNotifier.setNotifyOnSongChange(settings.notifyOnSongChange());
    });
#endif
#else
    Araeplay::Notifier notifier(&playback,
                                &session,
                                &annotations,
                                &settings,
                                &windowActivity,
                                std::make_unique<Araeplay::KdeNotificationSender>());
#endif

    // The events of a group: a message in the window while a window is active, else a notification.
    Araeplay::GroupNotifier groupNotifier(playback.group(), &settings, &windowActivity, std::make_unique<Araeplay::KdeNotificationSender>());
    GroupNotifierForeign::instance = &groupNotifier;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPNOTIFIER)
    // S24: the Rust notifier is the QML singleton "GroupNotifier".
    Araeplay::KdeNotificationSender rustGroupSender;
    Araeplay::Rust::GroupNotifier rustGroupNotifier;
    rustGroupNotifier.setSender(&rustGroupSender);
    rustGroupNotifier.setWindowState(&windowActivity);
#if defined(ARAEPLAY_RUST_APPSETTINGS)
    rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    QObject::connect(&rustSettings, &Araeplay::Rust::AppSettings::notifyGroupEventsChanged, &rustGroupNotifier, [&rustSettings, &rustGroupNotifier]() {
        rustGroupNotifier.setNotifyGroupEvents(rustSettings.notifyGroupEventsValue());
    });
#else
    rustGroupNotifier.setNotifyGroupEvents(settings.notifyGroupEvents());
    QObject::connect(&settings, &Araeplay::AppSettings::notifyGroupEventsChanged, &rustGroupNotifier, [&settings, &rustGroupNotifier]() {
        rustGroupNotifier.setNotifyGroupEvents(settings.notifyGroupEvents());
    });
#endif
    GroupNotifierRustForeign::instance = &rustGroupNotifier;
#endif

    // Not stored: the timer ends with the application. The shortcut "Sleep Timer" cancels a timer or starts one.
    Araeplay::SleepTimer sleepTimer(&playback);
    SleepTimerForeign::instance = &sleepTimer;
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SLEEPTIMER)
    // S16: the Rust sleep timer is the QML singleton "SleepTimer". The C++ timer above stays for the C++ glue and gets no shortcut.
    Araeplay::Rust::SleepTimer rustSleepTimer;
    SleepTimerRustForeign::instance = &rustSleepTimer;
#if defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
    QObject::connect(&rustShortcuts, &Araeplay::Rust::GlobalShortcuts::sleepTimerRequested, &rustSleepTimer, [&rustSleepTimer]() {
        rustSleepTimer.toggle();
    });
#else
    QObject::connect(&shortcuts, &Araeplay::GlobalShortcuts::sleepTimerRequested, &rustSleepTimer, [&rustSleepTimer]() {
        rustSleepTimer.toggle();
    });
#endif
#else
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
    QObject::connect(&rustShortcuts, &Araeplay::Rust::GlobalShortcuts::sleepTimerRequested, &sleepTimer, &Araeplay::SleepTimer::toggle);
#else
    QObject::connect(&shortcuts, &Araeplay::GlobalShortcuts::sleepTimerRequested, &sleepTimer, &Araeplay::SleepTimer::toggle);
#endif
#endif

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("cover"), new Araeplay::CoverArtImageProvider(&session));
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

    // The media player interface for the desktop. When the bus or the name is not available, the player runs without it.
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
    Araeplay::Rust::MprisLink rustMpris;
    if (!rustMpris.start()) {
        qWarning().noquote() << "The player runs without MPRIS:" << rustMpris.errorMessage();
    }
#if defined(ARAEPLAY_RUST_PLAYBACK)
    QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::quitRequested, &rustPlayback, &Araeplay::Rust::Playback::requestQuit);
#else
    QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::quitRequested, &playback, &Araeplay::Playback::requestQuit);
#endif
#else
    Araeplay::Mpris mpris(&playback, &session);
    Araeplay::MprisExporter mprisExporter(&mpris, QDBusConnection::sessionBus());
    QString mprisError;
    if (!mprisExporter.start(&mprisError)) {
        qWarning().noquote() << "The player runs without MPRIS:" << mprisError;
    }
    QObject::connect(&mpris, &Araeplay::Mpris::quitRequested, &playback, &Araeplay::Playback::requestQuit);
#endif

    // The application has one main window. It is the only root object.
    QWindow *mainWindow = nullptr;
    for (QObject *root : engine.rootObjects()) {
        if (auto *window = qobject_cast<QWindow *>(root)) {
            mainWindow = window;
        }
    }
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_TRAYICON)
    std::unique_ptr<Araeplay::Shim::CloseToTray> closeToTray;
    if (mainWindow) {
        rustTray.setWindow(mainWindow);
#if defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
        rustShortcuts.setWindow(mainWindow);
#else
        shortcuts.setWindow(mainWindow);
#endif
#if defined(ARAEPLAY_RUST_APPSETTINGS) && defined(ARAEPLAY_RUST_PLAYBACK)
        closeToTray = std::make_unique<Araeplay::Shim::CloseToTray>(mainWindow, &rustSettings, &rustTray, [&rustPlayback] {
            return rustPlayback.getGroup() && rustPlayback.getGroup()->isHost();
        });
        QObject::connect(closeToTray.get(),
                         &Araeplay::Shim::CloseToTray::quitRequested,
                         &rustPlayback,
                         &Araeplay::Rust::Playback::requestQuit,
                         Qt::QueuedConnection);
#elif defined(ARAEPLAY_RUST_APPSETTINGS)
        closeToTray = std::make_unique<Araeplay::Shim::CloseToTray>(mainWindow, &rustSettings, &rustTray, [&playback] {
            return playback.quitNeedsConfirmation();
        });
        QObject::connect(closeToTray.get(), &Araeplay::Shim::CloseToTray::quitRequested, &playback, &Araeplay::Playback::requestQuit, Qt::QueuedConnection);
#endif
#if defined(ARAEPLAY_RUST_SESSION)
        QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::raiseRequested, &rustTray, &Araeplay::Rust::TrayIcon::showWindow);
#else
        QObject::connect(&mpris, &Araeplay::Mpris::raiseRequested, &rustTray, &Araeplay::Rust::TrayIcon::showWindow);
#endif
        QObject::connect(&rustTray, &Araeplay::Rust::TrayIcon::settingsRequested, mainWindow, [mainWindow]() {
            QMetaObject::invokeMethod(mainWindow, "openSettings", Q_ARG(QString, QString()));
        });
    }
#if defined(ARAEPLAY_RUST_PLAYBACK)
    QObject::connect(&rustTray, &Araeplay::Rust::TrayIcon::quitRequested, &rustPlayback, &Araeplay::Rust::Playback::requestQuit);
#else
    QObject::connect(&rustTray, &Araeplay::Rust::TrayIcon::quitRequested, &playback, &Araeplay::Playback::requestQuit);
#endif
#else
    std::unique_ptr<Araeplay::CloseToTray> closeToTray;
    if (mainWindow) {
        tray.setWindow(mainWindow);
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
        rustShortcuts.setWindow(mainWindow);
#else
        shortcuts.setWindow(mainWindow);
#endif
        closeToTray = std::make_unique<Araeplay::CloseToTray>(mainWindow, &settings, &tray, [&playback] { return playback.quitNeedsConfirmation(); });
        QObject::connect(closeToTray.get(), &Araeplay::CloseToTray::quitRequested, &playback, &Araeplay::Playback::requestQuit, Qt::QueuedConnection);
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
        QObject::connect(&rustMpris, &Araeplay::Rust::MprisLink::raiseRequested, &tray, &Araeplay::TrayIcon::showWindow);
#else
        QObject::connect(&mpris, &Araeplay::Mpris::raiseRequested, &tray, &Araeplay::TrayIcon::showWindow);
#endif
        QObject::connect(&tray, &Araeplay::TrayIcon::settingsRequested, mainWindow, [mainWindow]() {
            QMetaObject::invokeMethod(mainWindow, "openSettings", Q_ARG(QString, QString()));
        });
    }
    QObject::connect(&tray, &Araeplay::TrayIcon::quitRequested, &playback, &Araeplay::Playback::requestQuit);
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
    backend.start();
#else
    session.start();
#endif
    return app.exec();
}
