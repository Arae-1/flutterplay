// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The window of the application with a fake server, for the tests of the user interface.
// The fixture uses only the fake server. No test talks to a real server.

#include "core/player/clicktrack.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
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
#include "ui/glue/autotests/fakenotificationsender.h"
#include "ui/glue/autotests/fakeshortcutregistry.h"
#include "ui/glue/autotests/faketrayitem.h"
#include "ui/qmltypes.h"
#include "qmlaccess.h"

#include <KLocalizedQmlContext>

#include <QFile>
#include <QQmlApplicationEngine>
#include <QQmlIncubator>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

namespace Araeplay
{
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
    QObject *queueObject() { return Testing::child(&playback, "queue"); }
    QObject *equalizerObject() { return Testing::child(&playback, "equalizer"); }
    QObject *replayGainObject() { return Testing::child(&playback, "replayGain"); }

    // The cpp-only accessors. A test that needs a C++ only member (not a property, not an invokable, not a signal) uses these. The name has
    // "cppOnly" in it, so a search finds each such use. A Rust object has no such member: the test needs another way for the Rust build.
    Session &cppOnlySession() { return session; }
    Playback &cppOnlyPlayback() { return playback; }
    OfflineManager &cppOnlyOffline() { return offline; }
    GlobalShortcuts &cppOnlyGlobalShortcuts() { return *shortcuts; }
    /// The fake registry of the global shortcuts. Null before load(). A test uses it to act as the desktop service.
    Testing::FakeShortcutRegistry &cppOnlyShortcutRegistry() { return *shortcutRegistry; }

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
} // namespace Araeplay
