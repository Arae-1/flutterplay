// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The window of the application with a fake server, for the tests of the user interface.
// The fixture uses only the fake server. No test talks to a real server.

#include "testing/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "ui/autotests/fakenotificationsender.h"
#include "ui/qmltypes.h"
#include "ui/shim/recordsdata.h"
#include "ui/shim/sortspec.h"
#include "qmlaccess.h"

#if !ARAEPLAY_UI_RUST
#include "core/theme/dynamiccolors.h"
#include "testing/fakediscovery.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appshortcuts.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/discordcontroller.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/dynamictheme.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/groupnotifier.h"
#include "ui/glue/listeningstats.h"
#include "ui/glue/lyricscontroller.h"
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
#include "ui/autotests/fakeshortcutregistry.h"
#include "ui/autotests/faketrayitem.h"
#endif

#if ARAEPLAY_UI_RUST
#include "araeplay_desktop/src/annotations.cxxqt.h"
#include "araeplay_desktop/src/app_settings.cxxqt.h"
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/bookmarks.cxxqt.h"
#include "araeplay_desktop/src/dynamic_theme.cxxqt.h"
#include "araeplay_desktop/src/global_shortcuts.cxxqt.h"
#include "araeplay_desktop/src/group_notifier.cxxqt.h"
#include "araeplay_desktop/src/group_text.cxxqt.h"
#include "araeplay_desktop/src/listening_stats.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/offline.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playlists.cxxqt.h"
#include "araeplay_desktop/src/queue_schedule.cxxqt.h"
#include "araeplay_desktop/src/radio.cxxqt.h"
#include "araeplay_desktop/src/scrobbler.cxxqt.h"
#include "araeplay_desktop/src/search.cxxqt.h"
#include "araeplay_desktop/src/sleep_timer.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "araeplay_desktop/src/tray.cxxqt.h"
#include "ui/shim/coverprovider.h"
#include "ui/shim/rustofflinesettingsstore.h"
#include "ui/shim/shortcutparts.h"
#include "ui/shim/visualiserparts.h"
#include "ui/shim/discordparts.h"
#include "ui/shim/grouptexts.h"
#endif

#include <KLocalizedQmlContext>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJSValue>
#include <QMutex>
#include <QMutexLocker>
#include <QQmlApplicationEngine>
#include <QQmlIncubator>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QTest>

#include <QUrl>

#include <memory>
#include <string>

/// The declared name of the enum OfflineController::Kind in a method of the glue object. The Rust enum keeps the class in its name.
#if ARAEPLAY_UI_RUST
inline constexpr const char *offlineKindTypeName = "OfflineControllerKind";
#else
inline constexpr const char *offlineKindTypeName = "Kind";
#endif

/// The declared name of the enum GroupPlayback::GroupMode in a method of the group object. The Rust enum keeps its class in its name.
#if ARAEPLAY_UI_RUST
inline constexpr const char *groupModeTypeName = "GroupPlaybackGroupMode";
#else
inline constexpr const char *groupModeTypeName = "Araeplay::GroupMode";
#endif

namespace Araeplay
{
#if !ARAEPLAY_UI_RUST
class UiFixture
{
public:
    /// An address that no one answers (the reserved name ".invalid"), so a test never reaches the real service by mistake.
    static LrclibClient::Options defaultTestLrclibOptions()
    {
        LrclibClient::Options options;
        options.baseUrl = QUrl(QStringLiteral("https://lrclib.example.invalid"));
        return options;
    }

    /// The window keeps its settings in "configFile". The fake library has "artists" artists with "albums" albums each and "songs" songs in each album.
    explicit UiFixture(const QString &configFile, int artists = 6, int albums = 3, int songs = 5)
        : server(artists, albums, songs)
        , session(data.path(), cache.path(), &credentials)
        , playback(&session)
        , search(&session)
        , offline(session.transport())
        , settings(KSharedConfig::openConfig(configFile, KConfig::SimpleConfig))
        , appShortcuts(KSharedConfig::openConfig(configFile, KConfig::SimpleConfig))
        , configPath(configFile)
    {
    }

    ~UiFixture()
    {
        // The engine must not be destroyed while the window still makes items in the background.
        if (QQmlIncubationController *incubator = engine.incubationController()) {
            static_cast<void>(QTest::qWaitFor(
                [incubator]() {
                    return incubator->incubatingObjectCount() == 0;
                },
                5'000));
        }
        SessionForeign::instance = nullptr;
        PlaybackForeign::instance = nullptr;
        SearchForeign::instance = nullptr;
        ScrobblerForeign::instance = nullptr;
        AnnotationsForeign::instance = nullptr;
        PlaylistsForeign::instance = nullptr;
        BookmarksForeign::instance = nullptr;
        RadioForeign::instance = nullptr;
        ListeningStatsForeign::instance = nullptr;
        AppSettingsForeign::instance = nullptr;
        AppShortcutsForeign::instance = nullptr;
        TrayIconForeign::instance = nullptr;
        GlobalShortcutsForeign::instance = nullptr;
        GroupNotifierForeign::instance = nullptr;
        LyricsForeign::instance = nullptr;
        OfflineForeign::instance = nullptr;
        DynamicThemeForeign::instance = nullptr;
        DiscordForeign::instance = nullptr;
        VisualiserForeign::instance = nullptr;
        SleepTimerForeign::instance = nullptr;
    }

    /// Start the server and the player, and load the window. The window shows the setup page.
    /// A test can give its own provider for the images "image://cover/". The engine owns it.
    bool load(QQuickAsyncImageProvider *coverProvider = nullptr)
    {
        if (!server.start() || !audioDir.isValid()) {
            return false;
        }
        // The songs of the fake server are a click track of 30 seconds. The audio output is the null output.
        const QString track = audioDir.filePath(QStringLiteral("click.wav"));
        if (!writeClickTrack(track, 30)) {
            return false;
        }
        QFile file(track);
        if (!file.open(QIODevice::ReadOnly)) {
            return false;
        }
        server.streamData = file.readAll();

        // The groups are announced and found with fake objects, so no test touches the network of the machine.
        playback.setGroupDiscovery(&publisher, &browserBackend);
        playback.setOfflineCache(&offline);
        MpvPlayer::Options playerOptions;
        playerOptions.audioOutput = QStringLiteral("null");
        if (!playback.initialize(playerOptions)) {
            return false;
        }
        scrobbler = std::make_unique<Scrobbler>(&session, &playback);
        annotations = std::make_unique<Annotations>(&session, &playback, &search);
        playlists = std::make_unique<Playlists>(&session, &playback);
        bookmarks = std::make_unique<Bookmarks>(&session, &playback);
        radioStations = std::make_unique<RadioStations>(&session, &playback);
        listeningStats = std::make_unique<ListeningStats>(&session);
        SessionForeign::instance = &session;
        PlaybackForeign::instance = &playback;
        SearchForeign::instance = &search;
        ScrobblerForeign::instance = scrobbler.get();
        AnnotationsForeign::instance = annotations.get();
        PlaylistsForeign::instance = playlists.get();
        BookmarksForeign::instance = bookmarks.get();
        RadioForeign::instance = radioStations.get();
        ListeningStatsForeign::instance = listeningStats.get();
        AppSettingsForeign::instance = &settings;
        AppShortcutsForeign::instance = &appShortcuts;
        auto fakeItem = std::make_unique<Testing::FakeTrayItem>();
        trayItem = fakeItem.get();
        tray = std::make_unique<TrayIcon>(std::move(fakeItem), playback.controller());
        TrayIconForeign::instance = tray.get();
        auto fakeRegistry = std::make_unique<Testing::FakeShortcutRegistry>(globalShortcutsAvailable);
        shortcutRegistry = fakeRegistry.get();
        shortcuts = std::make_unique<GlobalShortcuts>(std::move(fakeRegistry), playback.controller());
        GlobalShortcutsForeign::instance = shortcuts.get();
        auto fakeSender = std::make_unique<Testing::FakeNotificationSender>();
        groupSender = fakeSender.get();
        groupNotifier = std::make_unique<GroupNotifier>(playback.group(), &settings, &windowState, std::move(fakeSender));
        GroupNotifierForeign::instance = groupNotifier.get();
        // The lyrics lookup uses the fake LRCLIB server of the test, and the test may replace its address in "lrclibOptions".
        lyrics = std::make_unique<LyricsController>(&session, &playback, lrclibOptions);
        LyricsForeign::instance = lyrics.get();
        // The settings are bound like the application binds them.
        settings.bindPlayback(playback.controller());
        settings.bindEqualizer(playback.equalizer());
        settings.bindReplayGain(playback.replayGain());
        settings.bindStreaming(&playback);
        settings.bindQueue(&playback);
        settings.bindGroup(playback.group());
        settings.bindScrobbler(scrobbler.get());
        settings.bindLyrics(lyrics.get());
        // The offline cache is wired like in the application. Its files go to the data folder of the fixture, which is a temporary folder.
        offlineBinding = std::make_unique<OfflineBinding>(&session, &offline, lyrics->service(), &settings);
        offlineController = std::make_unique<OfflineController>(&session, &offline, &settings);
        OfflineForeign::instance = offlineController.get();
        dynamicTheme = std::make_unique<DynamicTheme>(&session, playback.controller(), &settings);
        DynamicThemeForeign::instance = dynamicTheme.get();
        discord = std::make_unique<DiscordController>(playback.controller(), KSharedConfig::openConfig(configPath, KConfig::SimpleConfig));
        // No test talks to a real Discord: the client looks only in an empty folder of the test.
        discord->observer()->client()->setSocketDirectories({data.path()});
        discord->bindSession(&session);
        DiscordForeign::instance = discord.get();
        visualiser = std::make_unique<VisualiserController>(playback.player(), playback.controller(), KSharedConfig::openConfig(configPath, KConfig::SimpleConfig));
        VisualiserForeign::instance = visualiser.get();
        sleepTimer = std::make_unique<SleepTimer>(&playback);
        SleepTimerForeign::instance = sleepTimer.get();

        engine.addImageProvider(QStringLiteral("cover"), coverProvider ? coverProvider : new CoverArtImageProvider(&session));
        KLocalization::setupLocalizedContext(&engine);
        engine.loadFromModule("local.arae.araeplay.app", "Main");
        if (engine.rootObjects().isEmpty()) {
            return false;
        }
        window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
        tray->setWindow(window);
        session.start();
        return window != nullptr;
    }

    // The accessors of the glue objects. Each one gives the object as a QObject *, as QML sees it. A test reads the properties, calls the
    // invokable methods, and spies on the signals of the object, and it does not call the C++ members. Then the same test can run with an
    // object that is not a C++ class. The name of an accessor is the name of the object and "Object". The accessors of the scrobbler, the
    // annotations, and the other objects that load() makes give null before load().
    QObject *sessionObject() { return &session; }
    QObject *playbackObject() { return &playback; }
    QObject *searchObject() { return &search; }
    QObject *settingsObject() { return &settings; }
    QObject *appShortcutsObject() { return &appShortcuts; }
    QObject *scrobblerObject() { return scrobbler.get(); }
    QObject *annotationsObject() { return annotations.get(); }
    QObject *playlistsObject() { return playlists.get(); }
    QObject *bookmarksObject() { return bookmarks.get(); }
    QObject *radioStationsObject() { return radioStations.get(); }
    QObject *listeningStatsObject() { return listeningStats.get(); }
    QObject *lyricsObject() { return lyrics.get(); }
    QObject *offlineControllerObject() { return offlineController.get(); }
    QObject *dynamicThemeObject() { return dynamicTheme.get(); }
    QObject *discordObject() { return discord.get(); }
    QObject *visualiserObject() { return visualiser.get(); }
    QObject *sleepTimerObject() { return sleepTimer.get(); }
    QObject *trayObject() { return tray.get(); }
    QObject *shortcutsObject() { return shortcuts.get(); }
    QObject *groupNotifierObject() { return groupNotifier.get(); }
    // The parts of the playback object. QML reaches them with the properties of the same name.
    QObject *controllerObject() { return Testing::child(&playback, "controller"); }
    /// The group of the playback object, as a QObject. The C++ and the Rust object have the same properties and invokable methods.
    QObject *groupObject() { return playback.group(); }
    /// The fake sender of the group notices.
    Testing::FakeNotificationSender &groupSenderFake() { return *groupSender; }
    QObject *queueObject() { return Testing::child(&playback, "queue"); }
    QObject *equalizerObject() { return Testing::child(&playback, "equalizer"); }
    QObject *replayGainObject() { return Testing::child(&playback, "replayGain"); }

    // The cpp-only accessors. A test that needs a C++ only member (not a property, not an invokable, not a signal) uses these. The name has
    // "cppOnly" in it, so a search finds each such use. A Rust object has no such member: the test needs another way for the Rust build.
    Session &cppOnlySession() { return session; }
    Playback &cppOnlyPlayback() { return playback; }
    OfflineManager &cppOnlyOffline() { return offline; }
    DynamicTheme &cppOnlyDynamicTheme() { return *dynamicTheme; }
    /// The scheme in use, or the default scheme while the object is not active.
    DynamicColors::Scheme cppOnlyDynamicScheme() const
    {
        const DynamicColors::Scheme *scheme = dynamicTheme->scheme();
        return scheme ? *scheme : DynamicColors::Scheme{};
    }
    GlobalShortcuts &cppOnlyGlobalShortcuts() { return *shortcuts; }
    /// The fake registry of the global shortcuts. Null before load(). A test uses it to act as the desktop service.
    Testing::FakeShortcutRegistry &cppOnlyShortcutRegistry() { return *shortcutRegistry; }

    // The desktop services of the test. A test calls these and does not touch the fake objects. The Rust window has the same calls.
    void setTrayAvailable(bool available) { trayItem->setAvailable(available); }
    void triggerTrayMenu(const QString &id) { trayItem->action(id)->trigger(); }
    void triggerGlobalShortcut(const QString &id) { shortcuts->action(id)->trigger(); }
    void simulateGlobalShortcutChanged(const QString &id, const QString &sequence)
    {
        shortcutRegistry->simulateShortcutChanged(shortcuts->action(id), QKeySequence(sequence));
    }
    /// The free space that the offline downloader reports, in bytes.
    void setFreeSpaceBytes(qint64 bytes) { offline.downloader()->setFreeSpaceFunction([bytes](const QString &) { return bytes; }); }
    /// The time between two probes of the server in offline mode, in milliseconds. A test changes it after load().
    void setOfflineProbeIntervalMs(int ms) { session.offlineMode()->setProbeIntervalMs(ms); }

    /// Sign in to the fake server and wait until the library is there.
    bool connectToServer()
    {
        session.connectToServer(QStringLiteral("Home"), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        return QTest::qWaitFor([this]() { return session.state() == Session::Ready; }, 15'000)
            && QTest::qWaitFor([this]() { return !session.isSyncing(); }, 30'000);
    }

    /// Give the window the keyboard focus, as the window manager does for a window that the user opened.
    bool activate()
    {
        window->requestActivate();
        return QTest::qWaitFor([this]() { return window->isActive(); }, 5'000);
    }

    Testing::FakePublisher publisher;
    Testing::FakeBrowserBackend browserBackend;
    Testing::FakeNavidrome server;
    QTemporaryDir data;
    QTemporaryDir cache;
    QTemporaryDir audioDir;
    Testing::MemoryCredentialStore credentials;
    Session session;
    Playback playback;
    Search search;
    OfflineManager offline;
    std::unique_ptr<Scrobbler> scrobbler; ///< Made in load(), when the playback object is ready.
    std::unique_ptr<Annotations> annotations;
    std::unique_ptr<Playlists> playlists;
    std::unique_ptr<Bookmarks> bookmarks;
    std::unique_ptr<RadioStations> radioStations;
    std::unique_ptr<ListeningStats> listeningStats;
    /// The options of the lrclib client. A test sets them before load(). The default address is the real service, which no test may use:
    /// the default here is an address that no server listens on.
    LrclibClient::Options lrclibOptions = defaultTestLrclibOptions();
    std::unique_ptr<LyricsController> lyrics; ///< Made in load().
    AppSettings settings;
    AppShortcuts appShortcuts;
    bool globalShortcutsAvailable = true;
    QString configPath; ///< The file of the settings.
    std::unique_ptr<OfflineBinding> offlineBinding; ///< Made in load(), after the lyrics object.
    std::unique_ptr<OfflineController> offlineController; ///< Made in load().
    std::unique_ptr<DynamicTheme> dynamicTheme; ///< Made in load().
    std::unique_ptr<DiscordController> discord; ///< Made in load().
    std::unique_ptr<VisualiserController> visualiser; ///< Made in load().
    std::unique_ptr<SleepTimer> sleepTimer; ///< Made in load().
    std::unique_ptr<TrayIcon> tray; ///< Made in load(). The item is a fake one.
    Testing::FakeTrayItem *trayItem = nullptr;
    Testing::FakeWindowState windowState{true}; ///< The window counts as active, so the group events are messages in the window.
    std::unique_ptr<GroupNotifier> groupNotifier; ///< Made in load(). The sender is a fake one.
    Testing::FakeNotificationSender *groupSender = nullptr;
    std::unique_ptr<GlobalShortcuts> shortcuts; ///< Made in load(). The registry is a fake one.
    Testing::FakeShortcutRegistry *shortcutRegistry = nullptr;
    QQmlApplicationEngine engine;
    QQuickWindow *window = nullptr;
};
#endif

#if ARAEPLAY_UI_RUST
namespace Testing
{
namespace SortField
{
inline const QString Name = QStringLiteral("name");
inline const QString Time = QStringLiteral("time");
inline const QString Title = QStringLiteral("title");
inline const QString Artist = QStringLiteral("artist");
inline const QString Album = QStringLiteral("album");
inline const QString Year = QStringLiteral("year");
inline const QString Added = QStringLiteral("added");
inline const QString Plays = QStringLiteral("plays");
inline const QString Rating = QStringLiteral("rating");
inline const QString Albums = QStringLiteral("albums");
inline const QString Songs = QStringLiteral("songs");
inline const QString Duration = QStringLiteral("duration");
inline const QString Changed = QStringLiteral("changed");
inline const QString Order = QStringLiteral("order");
inline const QString Relevance = QStringLiteral("relevance");
inline const QString Random = QStringLiteral("random");
} // namespace SortField

class DynamicColors
{
public:
    struct ColorSet {
        QRgb background = 0;
        QRgb alternateBackground = 0;
        QRgb text = 0;
        QRgb secondaryText = 0;
        QRgb link = 0;
        QRgb visitedLink = 0;
        QRgb negativeText = 0;
        QRgb neutralText = 0;
        QRgb positiveText = 0;
        QRgb accent = 0;

        bool operator==(const ColorSet &other) const = default;
    };

    struct Scheme {
        ColorSet window;
        ColorSet view;
        ColorSet button;
        ColorSet header;
        ColorSet selection;
        ColorSet tooltip;
        double disabledFade = 0.0;

        bool operator==(const Scheme &other) const = default;
    };

    struct Contrast {
        static constexpr double kText = 4.5;
        static constexpr double kLargeOrControl = 3.0;
    };
};

/// The scheme from the flat list of the Rust object (the order of scheme_colours in the Rust file). The default scheme for an empty list.
inline DynamicColors::Scheme schemeFromFlat(const ::rust::Vec<uint32_t> &flat, double disabledFade)
{
    DynamicColors::Scheme scheme;
    if (flat.size() < 60) {
        return scheme;
    }
    DynamicColors::ColorSet *sets[] = {&scheme.window, &scheme.view, &scheme.button, &scheme.header, &scheme.selection, &scheme.tooltip};
    for (int i = 0; i < 6; ++i) {
        const uint32_t *v = flat.data() + i * 10;
        DynamicColors::ColorSet &set = *sets[i];
        set.background = v[0];
        set.alternateBackground = v[1];
        set.text = v[2];
        set.secondaryText = v[3];
        set.link = v[4];
        set.visitedLink = v[5];
        set.negativeText = v[6];
        set.neutralText = v[7];
        set.positiveText = v[8];
        set.accent = v[9];
    }
    scheme.disabledFade = disabledFade;
    return scheme;
}
} // namespace Testing

/// The window of the Rust program with a fake server and the null audio output. It makes the same objects as "main" in rust mode
/// (src/ui/main.cpp), with the test platform: a fake tray, fake global shortcuts, and a fake notification sender. The settings are in
/// the file "configFile". The fixture takes its objects by value, so a test reads them as the C++ fixture does.
class RustUiApp
{
public:
    /// The fake library has "artists" artists with "albums" albums each and "songs" songs in each album.
    explicit RustUiApp(const QString &configFile, int artists = 6, int albums = 3, int songs = 5)
        : server(artists, albums, songs)
        , configPath(configFile)
        , prepared(data.path(), cache.path(), wallet)
    {
        // The file is set before any change, as the C++ fixture opens it in its constructor. A change made before load() is kept.
        settings.setConfigPath(configPath);
    }

    ~RustUiApp()
    {
        // The engine must not be destroyed while the window still makes items in the background.
        if (QQmlIncubationController *incubator = engine.incubationController()) {
            static_cast<void>(QTest::qWaitFor(
                [incubator]() {
                    return incubator->incubatingObjectCount() == 0;
                },
                5'000));
        }
        SessionForeign::instance = nullptr;
        PlaybackRustForeign::instance = nullptr;
        SearchRustForeign::instance = nullptr;
        AnnotationsRustForeign::instance = nullptr;
        PlaylistsRustForeign::instance = nullptr;
        BookmarksRustForeign::instance = nullptr;
        RadioRustForeign::instance = nullptr;
        ListeningStatsRustForeign::instance = nullptr;
        ScrobblerRustForeign::instance = nullptr;
        LyricsRustForeign::instance = nullptr;
        AppSettingsRustForeign::instance = nullptr;
        GroupTextRustForeign::instance = nullptr;
        DynamicThemeRustForeign::instance = nullptr;
        DiscordRustForeign::instance = nullptr;
        VisualiserRustForeign::instance = nullptr;
        OfflineRustForeign::instance = nullptr;
        TrayRustForeign::instance = nullptr;
        GlobalShortcutsRustForeign::instance = nullptr;
        AppShortcutsRustForeign::instance = nullptr;
        GroupNotifierRustForeign::instance = nullptr;
        SleepTimerRustForeign::instance = nullptr;
        BackendForeign::instance = nullptr;
    }

    /// Start the server and the core, and load the window. The window shows the setup page.
    /// A test can give its own provider for the images "image://cover/". The engine owns it.
    bool load(QQuickAsyncImageProvider *coverProvider = nullptr)
    {
        if (!server.start() || !audioDir.isValid()) {
            return false;
        }
        // The songs of the fake server are a click track of 30 seconds, and the audio output is the null output.
        const QString track = audioDir.filePath(QStringLiteral("click.wav"));
        if (!writeClickTrack(track, 30)) {
            return false;
        }
        QFile file(track);
        if (!file.open(QIODevice::ReadOnly)) {
            return false;
        }
        server.streamData = file.readAll();

        settings.setConfigPath(configPath);
        settings.load();
        settings.bindCore();
        settings.bindPlayback(&playback);
        settings.bindLyrics(&lyrics);
        settings.bindScrobbler(&scrobbler);
        AppSettingsRustForeign::instance = &settings;
        QObject::connect(&playback, &Rust::Playback::restoreQueueChanged, &settings, [this]() {
            settings.setRestoreQueue(playback.restoreQueueValue());
        });
        QObject::connect(&playback, &Rust::Playback::queueWriteIntervalChanged, &settings, [this]() {
            settings.setQueueWriteInterval(playback.queueWriteIntervalValue());
        });
        QObject::connect(&playback, &Rust::Playback::maxStreamBitRateChanged, &settings, [this]() {
            settings.setMaxStreamBitRate(playback.maxStreamBitRateValue());
        });
        QObject::connect(&playback, &Rust::Playback::crossfadeSecondsChanged, &settings, [this]() {
            settings.setCrossfadeSeconds(playback.crossfadeSecondsValue());
        });
        QObject::connect(playback.getEqualizer(), &Rust::Equalizer::presetsChanged, &settings, [this]() {
            settings.syncEqualizerPresets(playback.getEqualizer());
        });
        QObject::connect(&lyrics, &Rust::LyricsController::lookupOnLrclibChanged, &settings, [this]() {
            settings.setLookupOnLrclib(lyrics.lookupOnLrclibValue());
        });
        QObject::connect(&settings, &Rust::AppSettings::dynamicThemeChanged, &theme, [this]() {
            theme.setDynamicThemeOption(settings.dynamicThemeValue());
        });
        QObject::connect(&settings, &Rust::AppSettings::notifyGroupEventsChanged, &groupNotifier, [this]() {
            groupNotifier.setNotifyGroupEvents(settings.notifyGroupEventsValue());
        });

        // The objects that the shim makes. The parent is "shimParent", so they end with this fixture.
        discord = Shim::makeDiscordController(KSharedConfig::openConfig(configPath, KConfig::SimpleConfig), &shimParent);
        visualiser = Shim::makeVisualiserController(KSharedConfig::openConfig(configPath, KConfig::SimpleConfig), &shimParent);
        appShortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(configPath, KConfig::SimpleConfig), &shimParent);
        // The tray and the global shortcuts act as the desktop services of the test. No real bus is used.
        tray.fakeUse(true);
        shortcuts.fakeUse(globalShortcutsAvailable, false);
        // The group notifier has a fake sender and a fake window, so no notification leaves the test.
        groupNotifier.setSender(&groupSender);
        groupNotifier.setWindowState(&windowState);
        groupNotifier.setNotifyGroupEvents(settings.notifyGroupEventsValue());
        theme.setDynamicThemeOption(settings.dynamicThemeValue());
        // The theme takes its cover from the song of the controller, at once, as the application does.
        theme.followController(playback.getController());
        QObject::connect(playback.getController(), &Rust::PlaybackController::currentSongInfoChanged, &theme, [this]() {
            theme.followController(playback.getController());
        });
        // The offline cache is bound like in the application.
        offline.setSettingsStore(&offlineStore);
        QObject::connect(&shortcuts, &Rust::GlobalShortcuts::sleepTimerRequested, &sleepTimer, [this]() {
            sleepTimer.toggle();
        });

        BackendForeign::instance = &session;
        PlaybackRustForeign::instance = &playback;
        SearchRustForeign::instance = &search;
        AnnotationsRustForeign::instance = &annotations;
        PlaylistsRustForeign::instance = &playlists;
        BookmarksRustForeign::instance = &bookmarks;
        RadioRustForeign::instance = &radioStations;
        ListeningStatsRustForeign::instance = &listeningStats;
        ScrobblerRustForeign::instance = &scrobbler;
        LyricsRustForeign::instance = &lyrics;
        GroupTextRustForeign::instance = &groupText;
        DynamicThemeRustForeign::instance = &theme;
        DiscordRustForeign::instance = discord;
        VisualiserRustForeign::instance = visualiser;
        OfflineRustForeign::instance = &offline;
        TrayRustForeign::instance = &tray;
        GlobalShortcutsRustForeign::instance = &shortcuts;
        AppShortcutsRustForeign::instance = appShortcuts;
        GroupNotifierRustForeign::instance = &groupNotifier;
        // The group shows a local refusal and the state of the group at once. It needs the notifier and the offline mode of the backend.
        playback.getGroup()->linkGroupNotifier(&groupNotifier);
        playback.getGroup()->linkOfflineMode(session.offlineModeOf());
        playback.linkOfflineMode(session.offlineModeOf());
        bookmarks.linkOfflineMode(session.offlineModeOf());
        radioStations.linkOfflineMode(session.offlineModeOf());
        SleepTimerRustForeign::instance = &sleepTimer;

        engine.addImageProvider(QStringLiteral("cover"), coverProvider ? coverProvider : new CoverArtProvider);
        KLocalization::setupLocalizedContext(&engine);
        engine.loadFromModule("local.arae.araeplay.app", "Main");
        if (engine.rootObjects().isEmpty()) {
            return false;
        }
        window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
        if (window) {
            tray.setWindow(window);
            shortcuts.setWindow(window);
        }
        session.start();
        return window != nullptr;
    }

    /// Sign in to the fake server and wait until the library is there.
    bool connectToServer()
    {
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        return QTest::qWaitFor([this]() { return session.getState() == Backend::BackendState::Ready; }, 15'000)
            && QTest::qWaitFor([this]() { return !session.getSyncing(); }, 30'000);
    }

    /// Give the window the keyboard focus, as the window manager does for a window that the user opened.
    bool activate()
    {
        window->requestActivate();
        return QTest::qWaitFor([this]() { return window->isActive(); }, 5'000);
    }

    // The accessors of the objects. Each gives the object as a QObject *, as QML sees it.
    QObject *sessionObject() { return &session; }
    QObject *playbackObject() { return &playback; }
    QObject *searchObject() { return &search; }
    QObject *settingsObject() { return &settings; }
    QObject *annotationsObject() { return &annotations; }
    QObject *playlistsObject() { return &playlists; }
    QObject *bookmarksObject() { return &bookmarks; }
    QObject *radioStationsObject() { return &radioStations; }
    QObject *listeningStatsObject() { return &listeningStats; }
    QObject *scrobblerObject() { return &scrobbler; }
    QObject *lyricsObject() { return &lyrics; }
    QObject *offlineControllerObject() { return &offline; }
    QObject *dynamicThemeObject() { return &theme; }
    QObject *sleepTimerObject() { return &sleepTimer; }
    QObject *discordObject() { return discord; }
    QObject *trayObject() { return &tray; }
    QObject *shortcutsObject() { return &shortcuts; }
    QObject *appShortcutsObject() { return appShortcuts; }
    QObject *groupNotifierObject() { return &groupNotifier; }
    // The desktop services of the test. A test calls these and does not touch the fake objects. The C++ window has the same calls.
    void setTrayAvailable(bool available) { tray.fakeSetAvailable(available); }
    void triggerTrayMenu(const QString &id) { tray.fakeTriggerMenu(id); }
    void triggerGlobalShortcut(const QString &id) { shortcuts.fakeTrigger(id, true); }
    void simulateGlobalShortcutChanged(const QString &id, const QString &sequence) { shortcuts.fakeSimulateChanged(id, sequence); }
    /// The free space that the offline downloader reports, in bytes.
    void setFreeSpaceBytes(qint64 bytes) { Testing::offline_test_free_bytes(bytes); }
    /// The time between two probes of the server in offline mode, in milliseconds. A test changes it after load().
    void setOfflineProbeIntervalMs(int ms) { Testing::offline_set_probe_interval(ms); }
    // The parts of the playback object. QML reaches them with the properties of the same name.
    QObject *controllerObject() { return playback.getController(); }
    /// The group of the playback object, as a QObject. The C++ and the Rust object have the same properties and invokable methods.
    QObject *groupObject() { return playback.getGroup(); }
    /// The fake sender of the group notices.
    Testing::FakeNotificationSender &groupSenderFake() { return groupSender; }
    /// The dynamic theme of the window. Its C++ only members (the count of calculations, the scheme) are read here.
    Rust::DynamicTheme &cppOnlyDynamicTheme() { return theme; }
    /// The scheme in use, read from the Rust object. The default scheme while the object is not active.
    Testing::DynamicColors::Scheme cppOnlyDynamicScheme() const { return Testing::schemeFromFlat(theme.schemeColours(), theme.schemeDisabledFade()); }
    QObject *queueObject() { return playback.getQueue(); }
    QObject *equalizerObject() { return playback.getEqualizer(); }
    QObject *replayGainObject() { return playback.getReplayGain(); }

    // The visualiser. The Rust object is a pointer (made in load()). The C++ window has the same accessor. A test reads its properties here.
    QObject *visualiserObject() { return visualiser; }

    /// The fake navidrome server of the test.
    Testing::FakeNavidrome server;
    QTemporaryDir data;
    QTemporaryDir cache;
    QTemporaryDir audioDir;
    QString configPath; ///< The file of the settings.
    QObject shimParent; ///< The parent of the objects that the shim makes. It deletes them with this fixture.
    ::rust::Box<Testing::TestWallet> wallet = Testing::new_test_wallet();
    /// Prepares the core in its constructor, before the objects below are made. Its destructor stops the core.
    struct Prepared {
        Prepared(const QString &dataDir, const QString &cacheDir, const ::rust::Box<Testing::TestWallet> &wallet)
        {
            const std::string data = dataDir.toStdString();
            const std::string cache = cacheDir.toStdString();
            Testing::prepare_test_app_null_audio(::rust::Str(data), ::rust::Str(cache), *wallet);
        }
        ~Prepared() { Testing::stop_test_app(); }
    } prepared;
    Backend session;
    Rust::Playback playback;
    Rust::Search search;
    Rust::Annotations annotations;
    Rust::Playlists playlists;
    Rust::Bookmarks bookmarks;
    Rust::RadioStations radioStations;
    Rust::ListeningStats listeningStats;
    Rust::Scrobbler scrobbler;
    Rust::LyricsController lyrics;
    Rust::AppSettings settings;
    Shim::RustOfflineSettingsStore offlineStore{&settings};
    Rust::GroupText groupText;
    Rust::DynamicTheme theme;
    Rust::OfflineController offline;
    Rust::TrayIcon tray;
    Rust::GlobalShortcuts shortcuts;
    Rust::GroupNotifier groupNotifier;
    Rust::SleepTimer sleepTimer;
    Testing::FakeNotificationSender groupSender;
    Testing::FakeWindowState windowState{true};
    Rust::DiscordController *discord = nullptr; ///< Made in load(). Off by default.
    Rust::VisualiserController *visualiser = nullptr; ///< Made in load(). Off by default.
    Rust::AppShortcuts *appShortcuts = nullptr; ///< Made in load().
    bool globalShortcutsAvailable = true;
    QQmlApplicationEngine engine;
    QQuickWindow *window = nullptr;
};

/// The test code uses the name "UiFixture" for the window of the running build.
using UiFixture = RustUiApp;
#endif

// The fake lrclib service of one test. The C++ fixture reads its lrclib options in load(). The Rust core reads its address when the
// fixture is made. So a test makes this object first, before the fixture, and calls useFor() before load(). Keep this object alive
// until the fixture ends.
class FakeLrclibAddress
{
public:
    /// The address of the fake service. It is a local test server, so plain http is allowed.
    explicit FakeLrclibAddress(const QUrl &address)
#if !ARAEPLAY_UI_RUST
        : m_address(address)
#endif
    {
#if ARAEPLAY_UI_RUST
        const std::string text = address.toString().toStdString();
        Testing::lyrics_lrclib_address(::rust::Str(text));
#endif
    }

    ~FakeLrclibAddress()
    {
#if ARAEPLAY_UI_RUST
        // An empty address keeps the closed port, so the next test does not reach the fake service.
        const std::string none;
        Testing::lyrics_lrclib_address(::rust::Str(none));
#endif
    }

    FakeLrclibAddress(const FakeLrclibAddress &) = delete;
    FakeLrclibAddress &operator=(const FakeLrclibAddress &) = delete;

    /// Use the fake service for the lookups of "fixture". Call it before load(). Rust mode reads the address in the constructor.
    void useFor(UiFixture &fixture) const
    {
#if ARAEPLAY_UI_RUST
        static_cast<void>(fixture);
#else
        fixture.lrclibOptions.baseUrl = m_address;
        fixture.lrclibOptions.allowPlainHttp = true;
#endif
    }

private:
#if !ARAEPLAY_UI_RUST
    QUrl m_address;
#endif
};

// The clock of the queue schedule, for the queue tests (tst_uiqueue.cpp). The name has "cppOnly" in it, so a search finds each use.
/// Set the clock of the queue schedule to "epochMs", in milliseconds since the epoch. A negative value takes the clock of the system.
/// The C++ schedule takes a function that gives the time. The Rust schedule takes the value.
inline void cppOnlySetScheduleClock(QObject *schedule, qint64 epochMs)
{
#if ARAEPLAY_UI_RUST
    static_cast<Rust::QueueSchedule *>(schedule)->setClockMs(epochMs);
#else
    QueueSchedule *cppSchedule = static_cast<QueueSchedule *>(schedule);
    if (epochMs < 0) {
        cppSchedule->setClock([]() { return QDateTime::currentDateTime(); });
    } else {
        const QDateTime fixed = QDateTime::fromMSecsSinceEpoch(epochMs);
        cppSchedule->setClock([fixed]() { return fixed; });
    }
#endif
}

#if ARAEPLAY_UI_RUST
// The window steps of the Rust tests. A test reads the items of the window by their object names, and it feeds the queue of the core.
// The helpers are in the namespace RustWindow, so their names do not clash with the helpers of a test file.
namespace RustWindow
{
/// The items below an item, in the order of the tree.
inline QList<QQuickItem *> itemsBelow(QQuickItem *root)
{
    QList<QQuickItem *> items;
    for (QQuickItem *child : root->childItems()) {
        items.append(child);
        items.append(itemsBelow(child));
    }
    return items;
}

/// The first item of the window with an object name, or null.
inline QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->objectName() == name) {
            return item;
        }
    }
    return nullptr;
}

/// The visible items of the window with an object name.
inline QList<QQuickItem *> itemsNamed(QQuickWindow *window, const QString &name)
{
    QList<QQuickItem *> result;
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->objectName() == name && item->isVisible()) {
            result.append(item);
        }
    }
    return result;
}

/// The visible button with a text.
inline QQuickItem *buttonWithText(QQuickWindow *window, const QString &text)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->isVisible() && item->metaObject()->indexOfProperty("text") >= 0 && item->property("text").toString() == text
            && item->metaObject()->indexOfSignal("clicked()") >= 0) {
            return item;
        }
    }
    return nullptr;
}

/// True when a visible item of the window has the text.
inline bool hasText(QQuickWindow *window, const QString &text)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->isVisible() && item->property("text").toString() == text) {
            return true;
        }
    }
    return false;
}

/// A click in the middle of an item.
inline void clickItem(QQuickWindow *window, QQuickItem *item)
{
    const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
}

/// The item of a menu with an object name. The items of a menu are not children of the menu in the tree of objects.
inline QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
{
    const QJSValue find = engine.evaluate(QStringLiteral(
        "(function(menu, name) {"
        "  for (var i = 0; i < menu.count; ++i) {"
        "    if (menu.itemAt(i).objectName === name) { return menu.itemAt(i); }"
        "  }"
        "  return null;"
        "})"));
    return find.call({engine.newQObject(menu), name}).toQObject();
}

/// Show the queue in the side panel, as the user does.
inline void showQueue(RustUiApp &fixture)
{
    fixture.settings.setSidePanelModule(QStringLiteral("queue"));
    fixture.settings.setSidePanelVisible(true);
    QTest::qWait(500);
}

/// Save the window as a PNG file in the folder of ARAEPLAY_SHOT_DIR. Nothing is saved when the variable is empty. Returns false on a failed save.
inline bool saveWindowImage(QQuickWindow *window, const QString &name)
{
    const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
    if (directory.isEmpty()) {
        return true;
    }
    QDir().mkpath(directory);
    QTest::qWait(500);
    return window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png")));
}

/// Show the songs in the view of the queue, with the row "current" as the current row. The feed of the core sends the songs, the current
/// row, the shuffle, and the play order "upcoming". The default play order is the rows after the current row. Returns the play order.
inline QList<int> feedQueue(const QList<Song> &songs, int current, bool shuffle = false, const QList<int> &upcoming = {})
{
    QList<int> order = upcoming;
    if (order.isEmpty()) {
        for (int row = current + 1; row < songs.size(); ++row) {
            order.append(row);
        }
    }
    QStringList items;
    for (const Song &song : songs) {
        items.append(QStringLiteral("%1:%2").arg(song.id).arg(song.durationMs));
    }
    const std::string spec = items.join(QLatin1Char(',')).toStdString();
    Testing::play_queue_feed_reset(::rust::Str(spec));
    Testing::play_queue_feed_player(current, shuffle, 0);
    QStringList texts;
    for (const int row : order) {
        texts.append(QString::number(row));
    }
    const std::string rows = texts.join(QLatin1Char(',')).toStdString();
    Testing::play_queue_feed_order(::rust::Str(rows));
    return order;
}

/// The cache file of a cover for a size. The file is in the cache of the core.
inline QString coverCachePath(const QString &id, int size)
{
    const QByteArray bytes = id.toUtf8();
    const ::rust::String raw = Testing::cover_cache_path(::rust::Str(bytes.constData(), static_cast<size_t>(bytes.size())), size);
    return QString::fromUtf8(raw.data(), static_cast<qsizetype>(raw.size()));
}

/// A cover provider that counts the requests for images, and gives them to the real provider.
class CountingCoverProvider : public CoverArtProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override
    {
        {
            const QMutexLocker locker(&m_mutex);
            m_ids.append(id);
        }
        return CoverArtProvider::requestImageResponse(id, requestedSize);
    }

    QStringList ids() const
    {
        const QMutexLocker locker(&m_mutex);
        return m_ids;
    }

private:
    mutable QMutex m_mutex;
    QStringList m_ids;
};
} // namespace RustWindow
#endif
} // namespace Araeplay
