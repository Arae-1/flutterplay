// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Registers the Rust QObjects (crate flutterplay_desktop) and shim value types for QML.
// The Rust classes do not use QML macros directly, so the macros are here with the foreign type mechanism.

#include "flutterplay_desktop/src/annotations.cxxqt.h"
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/app_shortcuts.cxxqt.h"
#include "flutterplay_desktop/src/artist_info_source.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/bookmarks.cxxqt.h"
#include "flutterplay_desktop/src/discord.cxxqt.h"
#include "flutterplay_desktop/src/dynamic_theme.cxxqt.h"
#include "flutterplay_desktop/src/equalizer.cxxqt.h"
#include "flutterplay_desktop/src/global_shortcuts.cxxqt.h"
#include "flutterplay_desktop/src/group_browser.cxxqt.h"
#include "flutterplay_desktop/src/group_notifier.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/group_text.cxxqt.h"
#include "flutterplay_desktop/src/home_album_list.cxxqt.h"
#include "flutterplay_desktop/src/http_api_link.cxxqt.h"
#include "flutterplay_desktop/src/library_model.cxxqt.h"
#include "flutterplay_desktop/src/listening_stats.cxxqt.h"
#include "flutterplay_desktop/src/lyrics.cxxqt.h"
#include "flutterplay_desktop/src/offline.cxxqt.h"
#include "flutterplay_desktop/src/play_history_core.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/playlists.cxxqt.h"
#include "flutterplay_desktop/src/queue_schedule.cxxqt.h"
#include "flutterplay_desktop/src/queue_sharing.cxxqt.h"
#include "flutterplay_desktop/src/radio.cxxqt.h"
#include "flutterplay_desktop/src/replay_gain.cxxqt.h"
#include "flutterplay_desktop/src/scrobbler.cxxqt.h"
#include "flutterplay_desktop/src/search.cxxqt.h"
#include "flutterplay_desktop/src/sleep_timer.cxxqt.h"
#include "flutterplay_desktop/src/stream_format.cxxqt.h"
#include "flutterplay_desktop/src/tray.cxxqt.h"
#include "flutterplay_desktop/src/visualiser.cxxqt.h"
#include "flutterplay_desktop/src/visualiser_item.cxxqt.h"
#include "ui/shim/enums.h"
#include "ui/shim/groupmode.h"
#include "ui/shim/sortoptions.h"
#include "ui/shim/sortspec.h"

#include <QJSEngine>
#include <QQmlEngine>
#include <QtQml/qqmlregistration.h>

/// The connection to the server. QML sees the enum "State" through the shim BackendEnums.
struct BackendForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Backend)
    QML_NAMED_ELEMENT(Backend)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::BackendEnums)

public:
    /// The application makes the backend and sets it here before it loads the QML.
    inline static Flutterplay::Backend *instance = nullptr;

    static Flutterplay::Backend *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The list of library items.
struct LibraryModelForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::LibraryModel)
    QML_NAMED_ELEMENT(LibraryModel)
};

/// One row of albums of the Home page. The page makes one object for each list and gives it the session.
struct HomeAlbumListForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::HomeAlbumList)
    QML_NAMED_ELEMENT(HomeAlbumList)
};

/// The information about one artist for its page. The page makes the object and gives it the session.
struct ArtistInfoSourceForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::ArtistInfoSource)
    QML_NAMED_ELEMENT(ArtistInfoSource)
};

/// The list of the plays for the page "History". The page makes the object and gives it the session.
struct PlayHistoryModelForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::PlayHistoryCoreModel)
    QML_NAMED_ELEMENT(PlayHistoryModel)
};

/// The cache of the library. It only tells the models that the cache changed.
struct LibraryServiceForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::LibraryService)
    QML_ANONYMOUS
};

/// The playback object. QML sees it as the singleton "Player".
struct PlaybackRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Playback)
    QML_NAMED_ELEMENT(Player)
    QML_SINGLETON

public:
    /// The application makes the playback object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Playback *instance = nullptr;

    static Flutterplay::Rust::Playback *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The playback controller belongs to the playback object.
struct PlaybackControllerForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::PlaybackController)
    QML_ANONYMOUS
};

/// The equalizer belongs to the playback object.
struct EqualizerForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Equalizer)
    QML_ANONYMOUS
};

/// The ReplayGain options belong to the playback object.
struct ReplayGainForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::ReplayGain)
    QML_ANONYMOUS
};

/// The queue is not made in QML. QML sees the enum "RepeatMode" through the shim PlayQueueModelEnums.
struct PlayQueueModelRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::PlayQueueModel)
    QML_NAMED_ELEMENT(PlayQueue)
    QML_UNCREATABLE("The play queue belongs to the playback object.")
    QML_EXTENDED(Flutterplay::PlayQueueModelEnums)
};

/// The times of the queue belong to the playback object.
struct QueueScheduleForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::QueueSchedule)
    QML_ANONYMOUS
};

/// The queue sharing belongs to the playback object.
struct QueueSharingForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::QueueSharing)
    QML_NAMED_ELEMENT(QueueSharing)
    QML_UNCREATABLE("The queue sharing belongs to the playback object.")
};

/// The play modes are not made in QML. QML sees the enum "ShuffleStyle" through the shim PlaybackModesEnums.
struct PlaybackModesRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::PlaybackModes)
    QML_NAMED_ELEMENT(PlaybackModes)
    QML_UNCREATABLE("The play modes belong to the play queue.")
    QML_EXTENDED(Flutterplay::PlaybackModesEnums)
};

/// The marks of the library items.
struct AnnotationsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Annotations)
    QML_NAMED_ELEMENT(Annotations)
    QML_SINGLETON

public:
    /// The application makes the annotations object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Annotations *instance = nullptr;

    static Flutterplay::Rust::Annotations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The offline cache for the user interface. QML sees the enums "Kind", "ItemState", and "Problem" through OfflineControllerEnums.
struct OfflineRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::OfflineController)
    QML_NAMED_ELEMENT(Offline)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::OfflineControllerEnums)

public:
    inline static Flutterplay::Rust::OfflineController *instance = nullptr;

    static Flutterplay::Rust::OfflineController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The list of the pins belongs to the offline object.
struct OfflinePinsModelRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::OfflinePinsModel)
    QML_ANONYMOUS
};

/// The offline mode belongs to the backend. QML sees the enum "State" through the shim OfflineModeEnums.
struct OfflineModeForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::OfflineMode)
    QML_NAMED_ELEMENT(OfflineMode)
    QML_UNCREATABLE("The offline mode belongs to the session.")
    QML_EXTENDED(Flutterplay::OfflineModeEnums)
};

/// The queue of the writes belongs to the backend. QML reads the number of writes that wait.
struct WriteQueueForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::WriteQueue)
    QML_ANONYMOUS
};

/// The playlists of the server.
struct PlaylistsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Playlists)
    QML_NAMED_ELEMENT(Playlists)
    QML_SINGLETON

public:
    /// The application makes the playlists object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Playlists *instance = nullptr;

    static Flutterplay::Rust::Playlists *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The bookmarks of the user.
struct BookmarksRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Bookmarks)
    QML_NAMED_ELEMENT(Bookmarks)
    QML_SINGLETON

public:
    /// The application makes the bookmarks object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Bookmarks *instance = nullptr;

    static Flutterplay::Rust::Bookmarks *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The internet radio stations.
struct RadioRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::RadioStations)
    QML_NAMED_ELEMENT(Radio)
    QML_SINGLETON

public:
    /// The application makes the radio object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::RadioStations *instance = nullptr;

    static Flutterplay::Rust::RadioStations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The listening statistics of the user.
struct ListeningStatsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::ListeningStats)
    QML_NAMED_ELEMENT(ListeningStats)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::ListeningStatsEnums)

public:
    /// The application makes the statistics and sets it here before it loads the QML.
    inline static Flutterplay::Rust::ListeningStats *instance = nullptr;

    static Flutterplay::Rust::ListeningStats *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The scrobbling switch and the private mode.
struct ScrobblerRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Scrobbler)
    QML_NAMED_ELEMENT(Scrobbler)
    QML_SINGLETON

public:
    /// The application makes the scrobbler and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Scrobbler *instance = nullptr;

    static Flutterplay::Rust::Scrobbler *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The sleep timer. The application makes it and sets it here before it loads the QML.
struct SleepTimerRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::SleepTimer)
    QML_NAMED_ELEMENT(SleepTimer)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::SleepTimerEnums)

public:
    inline static Flutterplay::Rust::SleepTimer *instance = nullptr;

    static Flutterplay::Rust::SleepTimer *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The lyrics of the song that plays. The application makes it and sets it here before it loads the QML.
struct LyricsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::LyricsController)
    QML_NAMED_ELEMENT(Lyrics)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::LyricsController *instance = nullptr;

    static Flutterplay::Rust::LyricsController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The system tray icon. The application makes it and sets it here before it loads the QML.
struct TrayRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::TrayIcon)
    QML_NAMED_ELEMENT(Tray)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::TrayIcon *instance = nullptr;

    static Flutterplay::Rust::TrayIcon *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The global shortcuts of the desktop. The application makes it and sets it here before it loads the QML.
struct GlobalShortcutsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::GlobalShortcuts)
    QML_NAMED_ELEMENT(Shortcuts)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::GlobalShortcuts *instance = nullptr;

    static Flutterplay::Rust::GlobalShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The shortcuts of the windows. main.cpp makes it with makeAppShortcuts (src/ui/shim/shortcutparts.h).
struct AppShortcutsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::AppShortcuts)
    QML_NAMED_ELEMENT(AppShortcuts)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::AppShortcuts *instance = nullptr;

    static Flutterplay::Rust::AppShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The search of the library.
struct SearchRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::Search)
    QML_NAMED_ELEMENT(Search)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::SearchEnums)

public:
    /// The application makes the search and sets it here before it loads the QML.
    inline static Flutterplay::Rust::Search *instance = nullptr;

    static Flutterplay::Rust::Search *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The Discord settings and connection state. The application makes it and sets it here before it loads the QML.
struct DiscordRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::DiscordController)
    QML_NAMED_ELEMENT(Discord)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::DiscordController *instance = nullptr;

    static Flutterplay::Rust::DiscordController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The visualiser settings and data. The application makes it and sets it here before it loads the QML.
struct VisualiserRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::VisualiserController)
    QML_NAMED_ELEMENT(Visualiser)
    QML_SINGLETON
    QML_EXTENDED(Flutterplay::VisualiserEnums)

public:
    inline static Flutterplay::Rust::VisualiserController *instance = nullptr;

    static Flutterplay::Rust::VisualiserController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The drawing item of the visualiser.
struct VisualiserItemRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::VisualiserItem)
    QML_NAMED_ELEMENT(VisualiserItem)
};

/// The colours from the cover of the song. The application makes it and sets it here before it loads the QML.
struct DynamicThemeRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::DynamicTheme)
    QML_NAMED_ELEMENT(DynamicTheme)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::DynamicTheme *instance = nullptr;

    static Flutterplay::Rust::DynamicTheme *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The persistent settings of the application. The application makes it and sets it here before it loads the QML.
struct AppSettingsRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::AppSettings)
    QML_NAMED_ELEMENT(AppSettings)
    QML_SINGLETON

public:
    /// The application makes the settings object and sets it here before it loads the QML.
    inline static Flutterplay::Rust::AppSettings *instance = nullptr;

    static Flutterplay::Rust::AppSettings *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The texts about audio streams. The engine makes the object.
struct StreamFormatForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::StreamFormat)
    QML_NAMED_ELEMENT(StreamFormat)
    QML_SINGLETON
};

/// The sort order of a list. A page sets it from a JavaScript object: `sort: ({field: "name", descending: false})`.
struct SortSpecForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::SortSpec)
    QML_VALUE_TYPE(sortSpec)
    QML_STRUCTURED_VALUE
};

/// The fields, texts, and rules of the sort orders. The class is a thin shim (src/ui/shim/sortoptions.h) over the Rust rules.
struct SortOptionsForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::SortOptions)
    QML_NAMED_ELEMENT(SortOptions)
    QML_SINGLETON
};

/// The group playing object belongs to the playback object. QML sees the enum "Role" through the shim GroupPlaybackEnums.
struct GroupPlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::GroupPlayback)
    QML_NAMED_ELEMENT(GroupPlayback)
    QML_EXTENDED(Flutterplay::GroupPlaybackEnums)
    QML_UNCREATABLE("The group belongs to the playback object.")
};

/// The list of the groups on the network belongs to the group object. QML sees the enum "Availability" through GroupBrowserEnums.
struct GroupBrowserForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::GroupBrowser)
    QML_NAMED_ELEMENT(GroupBrowser)
    QML_EXTENDED(Flutterplay::GroupBrowserEnums)
    QML_UNCREATABLE("The browser belongs to the group object.")
};

/// The values of the group mode (everyone controls, or the host controls). The values come from Flutterplay::GroupMode (src/ui/shim/groupmode.h).
class GroupModeValues : public QObject
{
    Q_OBJECT
    QML_NAMED_ELEMENT(GroupMode)
    QML_UNCREATABLE("The group mode has only values.")

public:
    enum Value {
        Equal = int(Flutterplay::GroupMode::Equal),
        HostControl = int(Flutterplay::GroupMode::HostControl),
    };
    Q_ENUM(Value)
};

/// The notifier of the group events. The application makes it and sets it here.
struct GroupNotifierRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::GroupNotifier)
    QML_NAMED_ELEMENT(GroupNotifier)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::GroupNotifier *instance = nullptr;

    static Flutterplay::Rust::GroupNotifier *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The texts about a group. The application makes it and sets it here.
struct GroupTextRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::GroupText)
    QML_NAMED_ELEMENT(GroupText)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::GroupText *instance = nullptr;

    static Flutterplay::Rust::GroupText *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The local HTTP/WebSocket remote-control server. The application makes it and sets it here.
struct HttpApiRustForeign {
    Q_GADGET
    QML_FOREIGN(Flutterplay::Rust::HttpApiLink)
    QML_NAMED_ELEMENT(HttpApi)
    QML_SINGLETON

public:
    inline static Flutterplay::Rust::HttpApiLink *instance = nullptr;

    static Flutterplay::Rust::HttpApiLink *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};
