// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Registers the C++ types of the libraries for QML.
// The libraries do not use QML macros, so the macros are here, with the foreign type mechanism.

// The header that cxx-qt writes for the Rust object PlayHistoryModel (crate araeplay_desktop).
#include "araeplay_desktop/src/play_history_model.cxxqt.h"
#include "core/library/librarymodel.h"
#include "core/library/libraryservice.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appshortcuts.h"
#include "ui/glue/artistinfosource.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/discordcontroller.h"
#include "ui/glue/dynamictheme.h"
#include "group/groupbrowser.h"
#include "group/groupplayback.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/groupnotifier.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/grouptext.h"
#include "ui/glue/homealbumlist.h"
#include "ui/glue/listeningstats.h"
#include "ui/glue/offlinecontroller.h"
#include "ui/glue/offlinepinsmodel.h"
#include "ui/glue/playback.h"
#include "ui/glue/playlists.h"
#include "ui/glue/radiostations.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/glue/sleeptimer.h"
#include "ui/glue/sortoptions.h"
#include "ui/glue/streamformat.h"
#include "ui/glue/trayicon.h"
#include "ui/glue/visualisercontroller.h"
#include "ui/glue/visualiseritem.h"

#include <QJSEngine>
#include <QQmlEngine>
#include <QtQml/qqmlregistration.h>

struct SessionForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Session)
    QML_NAMED_ELEMENT(Backend)
    QML_SINGLETON

public:
    /// The application makes the session and sets it here before it loads the QML.
    inline static Araeplay::Session *instance = nullptr;

    static Araeplay::Session *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct LibraryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryModel)
    QML_NAMED_ELEMENT(LibraryModel)
};

/// One row of albums of the Home page. The page makes one object for each list and gives it the session.
struct HomeAlbumListForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::HomeAlbumList)
    QML_NAMED_ELEMENT(HomeAlbumList)
};

/// The information about one artist for its page. The page makes the object and gives it the session.
struct ArtistInfoSourceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ArtistInfoSource)
    QML_NAMED_ELEMENT(ArtistInfoSource)
};

/// The list of the plays for the page "History". The page makes the object and gives it the session. The class is a Rust object.
struct PlayHistoryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlayHistoryModel)
    QML_NAMED_ELEMENT(PlayHistoryModel)
};

struct LibraryServiceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryService)
    QML_ANONYMOUS
};

struct PlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Playback)
    QML_NAMED_ELEMENT(Player)
    QML_SINGLETON

public:
    /// The application makes the playback object and sets it here before it loads the QML.
    inline static Araeplay::Playback *instance = nullptr;

    static Araeplay::Playback *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct PlaybackControllerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackController)
    QML_ANONYMOUS
};

struct EqualizerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Equalizer)
    QML_ANONYMOUS
};

struct ReplayGainForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ReplayGain)
    QML_ANONYMOUS
};

/// The queue is not made in QML. The name gives QML the enum of the repeat modes.
struct PlayQueueModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlayQueueModel)
    QML_NAMED_ELEMENT(PlayQueue)
    QML_UNCREATABLE("The play queue belongs to the playback object.")
};

struct QueueScheduleForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::QueueSchedule)
    QML_ANONYMOUS
};

/// The enums of the state and the modes are used in QML.
struct QueueSharingForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::QueueSharing)
    QML_NAMED_ELEMENT(QueueSharing)
    QML_UNCREATABLE("The queue sharing belongs to the playback object.")
};

/// The play modes are not made in QML. The name gives QML the enum of the shuffle styles.
struct PlaybackModesForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackModes)
    QML_NAMED_ELEMENT(PlaybackModes)
    QML_UNCREATABLE("The play modes belong to the play queue.")
};

struct AnnotationsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Annotations)
    QML_NAMED_ELEMENT(Annotations)
    QML_SINGLETON

public:
    /// The application makes the annotations object and sets it here before it loads the QML.
    inline static Araeplay::Annotations *instance = nullptr;

    static Araeplay::Annotations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The offline cache for the user interface. The application makes the object and sets it here before it loads the QML.
struct OfflineForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::OfflineController)
    QML_NAMED_ELEMENT(Offline)
    QML_SINGLETON

public:
    inline static Araeplay::OfflineController *instance = nullptr;

    static Araeplay::OfflineController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The list of the pins belongs to the offline object.
struct OfflinePinsModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::OfflinePinsModel)
    QML_ANONYMOUS
};

/// The offline mode belongs to the session. The name gives QML the enum of the states.
struct OfflineModeForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::OfflineMode)
    QML_NAMED_ELEMENT(OfflineMode)
    QML_UNCREATABLE("The offline mode belongs to the session.")
};

/// The queue of the writes belongs to the session. QML reads the number of writes that wait.
struct WriteQueueForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::WriteQueue)
    QML_ANONYMOUS
};

struct PlaylistsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Playlists)
    QML_NAMED_ELEMENT(Playlists)
    QML_SINGLETON

public:
    /// The application makes the playlists object and sets it here before it loads the QML.
    inline static Araeplay::Playlists *instance = nullptr;

    static Araeplay::Playlists *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct BookmarksForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Bookmarks)
    QML_NAMED_ELEMENT(Bookmarks)
    QML_SINGLETON

public:
    /// The application makes the bookmarks object and sets it here before it loads the QML.
    inline static Araeplay::Bookmarks *instance = nullptr;

    static Araeplay::Bookmarks *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct RadioForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::RadioStations)
    QML_NAMED_ELEMENT(Radio)
    QML_SINGLETON

public:
    /// The application makes the radio stations object and sets it here before it loads the QML.
    inline static Araeplay::RadioStations *instance = nullptr;

    static Araeplay::RadioStations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct ListeningStatsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ListeningStats)
    QML_NAMED_ELEMENT(ListeningStats)
    QML_SINGLETON

public:
    /// The application makes the listening statistics object and sets it here before it loads the QML.
    inline static Araeplay::ListeningStats *instance = nullptr;

    static Araeplay::ListeningStats *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct ScrobblerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Scrobbler)
    QML_NAMED_ELEMENT(Scrobbler)
    QML_SINGLETON

public:
    /// The application makes the scrobbler and sets it here before it loads the QML.
    inline static Araeplay::Scrobbler *instance = nullptr;

    static Araeplay::Scrobbler *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The sleep timer. The application makes the object and sets it here before it loads the QML.
struct SleepTimerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SleepTimer)
    QML_NAMED_ELEMENT(SleepTimer)
    QML_SINGLETON

public:
    inline static Araeplay::SleepTimer *instance = nullptr;

    static Araeplay::SleepTimer *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct LyricsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LyricsController)
    QML_NAMED_ELEMENT(Lyrics)
    QML_SINGLETON

public:
    /// The application makes the lyrics object and sets it here before it loads the QML.
    inline static Araeplay::LyricsController *instance = nullptr;

    static Araeplay::LyricsController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct TrayIconForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::TrayIcon)
    QML_NAMED_ELEMENT(Tray)
    QML_SINGLETON

public:
    /// The application makes the tray icon and sets it here before it loads the QML.
    inline static Araeplay::TrayIcon *instance = nullptr;

    static Araeplay::TrayIcon *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct GlobalShortcutsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GlobalShortcuts)
    QML_NAMED_ELEMENT(Shortcuts)
    QML_SINGLETON

public:
    /// The application makes the global shortcuts and sets them here before it loads the QML.
    inline static Araeplay::GlobalShortcuts *instance = nullptr;

    static Araeplay::GlobalShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct AppShortcutsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::AppShortcuts)
    QML_NAMED_ELEMENT(AppShortcuts)
    QML_SINGLETON

public:
    /// The application creates AppShortcuts and sets the pointer here before it loads QML.
    inline static Araeplay::AppShortcuts *instance = nullptr;

    static Araeplay::AppShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct SearchForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Search)
    QML_NAMED_ELEMENT(Search)
    QML_SINGLETON

public:
    /// The application makes the search object and sets it here before it loads the QML.
    inline static Araeplay::Search *instance = nullptr;

    static Araeplay::Search *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct DiscordForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::DiscordController)
    QML_NAMED_ELEMENT(Discord)
    QML_SINGLETON

public:
    /// The application makes the object and sets it here before it loads the QML.
    inline static Araeplay::DiscordController *instance = nullptr;

    static Araeplay::DiscordController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct VisualiserForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::VisualiserController)
    QML_NAMED_ELEMENT(Visualiser)
    QML_SINGLETON

public:
    /// The application makes the object and sets it here before it loads the QML.
    inline static Araeplay::VisualiserController *instance = nullptr;

    static Araeplay::VisualiserController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct VisualiserItemForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::VisualiserItem)
    QML_NAMED_ELEMENT(VisualiserItem)
};

struct DynamicThemeForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::DynamicTheme)
    QML_NAMED_ELEMENT(DynamicTheme)
    QML_SINGLETON

public:
    /// The application makes the object and sets it here before it loads the QML.
    inline static Araeplay::DynamicTheme *instance = nullptr;

    static Araeplay::DynamicTheme *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

struct AppSettingsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::AppSettings)
    QML_NAMED_ELEMENT(AppSettings)
    QML_SINGLETON

public:
    /// The application makes the settings object and sets it here before it loads the QML.
    inline static Araeplay::AppSettings *instance = nullptr;

    static Araeplay::AppSettings *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The texts about audio streams. The engine makes the object.
struct StreamFormatForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::StreamFormat)
    QML_NAMED_ELEMENT(StreamFormat)
    QML_SINGLETON
};

/// The sort order of a list. A page sets it from a JavaScript object: `sort: ({field: "name", descending: false})`.
struct SortSpecForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SortSpec)
    QML_VALUE_TYPE(sortSpec)
    QML_STRUCTURED_VALUE
};

/// The fields, texts, and rules of the sort orders. The engine makes the object.
struct SortOptionsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SortOptions)
    QML_NAMED_ELEMENT(SortOptions)
    QML_SINGLETON
};

/// The group playing object belongs to the playback object. The name gives QML the enum of the roles.
struct GroupPlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupPlayback)
    QML_NAMED_ELEMENT(GroupPlayback)
    QML_UNCREATABLE("The group belongs to the playback object.")
};

/// The list of the groups on the network belongs to the group object. The name gives QML the enum of the availability.
struct GroupBrowserForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupBrowser)
    QML_NAMED_ELEMENT(GroupBrowser)
    QML_UNCREATABLE("The browser belongs to the group object.")
};

/// The values of the group mode (everyone controls, or the host controls). The values are the values of Araeplay::GroupMode.
class GroupModeValues : public QObject
{
    Q_OBJECT
    QML_NAMED_ELEMENT(GroupMode)
    QML_UNCREATABLE("The group mode has only values.")

public:
    enum Value {
        Equal = int(Araeplay::GroupMode::Equal),
        HostControl = int(Araeplay::GroupMode::HostControl),
    };
    Q_ENUM(Value)
};

struct GroupNotifierForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupNotifier)
    QML_NAMED_ELEMENT(GroupNotifier)
    QML_SINGLETON

public:
    /// The application makes the notifier and sets it here before it loads the QML.
    inline static Araeplay::GroupNotifier *instance = nullptr;

    static Araeplay::GroupNotifier *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The texts about a group. The engine makes the object.
struct GroupTextForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupText)
    QML_NAMED_ELEMENT(GroupText)
    QML_SINGLETON
};
