// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Registers the C++ types of the libraries for QML.
// The libraries do not use QML macros, so the macros are here, with the foreign type mechanism.
//
// The CMake option ARAEPLAY_UI_BACKEND sets ARAEPLAY_UI_RUST (1 for the value "rust", else 0).
// Each QML type has one block. One QML name has one registration in one build.
// A block that has a Rust class selects it with `#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_<TYPE>)`.
// A slice that ports a type defines ARAEPLAY_RUST_<TYPE> above its block, includes the header of the Rust class, and writes the Rust block.
// Until then the C++ class stays registered in both modes.
#ifndef ARAEPLAY_UI_RUST
#define ARAEPLAY_UI_RUST 0
#endif

// The ported types (see the rule above). One line for each type that a Rust class replaces in `rust` mode.
#define ARAEPLAY_RUST_SESSION
#define ARAEPLAY_RUST_LIBRARYSERVICE
#define ARAEPLAY_RUST_OFFLINEMODE
#define ARAEPLAY_RUST_WRITEQUEUE
#define ARAEPLAY_RUST_STREAMFORMAT
#define ARAEPLAY_RUST_SORTOPTIONS
#define ARAEPLAY_RUST_APPSETTINGS
#define ARAEPLAY_RUST_APPSHORTCUTS
#define ARAEPLAY_RUST_LIBRARYMODEL
#define ARAEPLAY_RUST_HOMEALBUMLIST
#define ARAEPLAY_RUST_ARTISTINFOSOURCE
#define ARAEPLAY_RUST_PLAYBACKMODES
#define ARAEPLAY_RUST_PLAYQUEUEMODEL
#define ARAEPLAY_RUST_SEARCH
#define ARAEPLAY_RUST_LISTENINGSTATS
#define ARAEPLAY_RUST_PLAYHISTORYMODEL
#define ARAEPLAY_RUST_EQUALIZER
#define ARAEPLAY_RUST_REPLAYGAIN
#define ARAEPLAY_RUST_PLAYBACK
#define ARAEPLAY_RUST_PLAYBACKCONTROLLER
#define ARAEPLAY_RUST_ANNOTATIONS
#define ARAEPLAY_RUST_PLAYLISTS
#define ARAEPLAY_RUST_BOOKMARKS
#define ARAEPLAY_RUST_RADIO
#define ARAEPLAY_RUST_SCROBBLER
#define ARAEPLAY_RUST_SLEEPTIMER
#define ARAEPLAY_RUST_LYRICS
#define ARAEPLAY_RUST_TRAYICON
#define ARAEPLAY_RUST_GLOBALSHORTCUTS
#define ARAEPLAY_RUST_DYNAMICTHEME
#define ARAEPLAY_RUST_QUEUESCHEDULE
#define ARAEPLAY_RUST_QUEUESHARING
#define ARAEPLAY_RUST_GROUPTEXT
#define ARAEPLAY_RUST_GROUPBROWSER
#define ARAEPLAY_RUST_GROUPNOTIFIER
#define ARAEPLAY_RUST_GROUPPLAYBACK
#define ARAEPLAY_RUST_OFFLINE
#define ARAEPLAY_RUST_OFFLINEPINSMODEL
#define ARAEPLAY_RUST_DISCORD
#define ARAEPLAY_RUST_VISUALISER
#define ARAEPLAY_RUST_VISUALISERITEM

// The headers that cxx-qt writes for the Rust objects (crate araeplay_desktop).
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/play_history_model.cxxqt.h"
#include "araeplay_desktop/src/library_model.cxxqt.h"
#include "araeplay_desktop/src/home_album_list.cxxqt.h"
#include "araeplay_desktop/src/artist_info_source.cxxqt.h"
#include "araeplay_desktop/src/app_settings.cxxqt.h"
#include "araeplay_desktop/src/app_shortcuts.cxxqt.h"
#include "araeplay_desktop/src/search.cxxqt.h"
#include "araeplay_desktop/src/group_text.cxxqt.h"
#include "araeplay_desktop/src/group_browser.cxxqt.h"
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "araeplay_desktop/src/group_notifier.cxxqt.h"
#include "araeplay_desktop/src/listening_stats.cxxqt.h"
#include "araeplay_desktop/src/play_history_core.cxxqt.h"
#include "araeplay_desktop/src/equalizer.cxxqt.h"
#include "araeplay_desktop/src/queue_schedule.cxxqt.h"
#include "araeplay_desktop/src/queue_sharing.cxxqt.h"
#include "araeplay_desktop/src/replay_gain.cxxqt.h"
#include "araeplay_desktop/src/stream_format.cxxqt.h"
#include "araeplay_desktop/src/playback_modes.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/discord.cxxqt.h"
#include "araeplay_desktop/src/visualiser.cxxqt.h"
#include "araeplay_desktop/src/visualiser_item.cxxqt.h"
#include "araeplay_desktop/src/annotations.cxxqt.h"
#include "araeplay_desktop/src/playlists.cxxqt.h"
#include "araeplay_desktop/src/bookmarks.cxxqt.h"
#include "araeplay_desktop/src/radio.cxxqt.h"
#include "araeplay_desktop/src/scrobbler.cxxqt.h"
#include "araeplay_desktop/src/sleep_timer.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/tray.cxxqt.h"
#include "araeplay_desktop/src/global_shortcuts.cxxqt.h"
#include "araeplay_desktop/src/dynamic_theme.cxxqt.h"
#include "araeplay_desktop/src/offline.cxxqt.h"
#include "ui/shim/sortoptions.h"
// The enum names that QML sees for the Rust objects.
#include "ui/shim/enums.h"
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

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
/// The connection to the server. The class is a Rust object. QML sees the enum "State" through the shim BackendEnums.
struct BackendForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Backend)
    QML_NAMED_ELEMENT(Backend)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::BackendEnums)

public:
    /// The application makes the backend and sets it here before it loads the QML.
    inline static Araeplay::Backend *instance = nullptr;

    static Araeplay::Backend *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// Until the other glue classes are ported (S29), main.cpp and the fixture of the tests still make the C++ session and set it here.
/// This struct has no registration: QML sees the Rust backend only.
struct SessionForeign {
    inline static Araeplay::Session *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LIBRARYMODEL)
/// The list of library items. The class is a Rust object.
struct LibraryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::LibraryModel)
    QML_NAMED_ELEMENT(LibraryModel)
};
#else
struct LibraryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryModel)
    QML_NAMED_ELEMENT(LibraryModel)
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_HOMEALBUMLIST)
/// One row of albums of the Home page. The page makes one object for each list and gives it the session. The class is a Rust object.
struct HomeAlbumListForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::HomeAlbumList)
    QML_NAMED_ELEMENT(HomeAlbumList)
};
#else
/// One row of albums of the Home page. The page makes one object for each list and gives it the session.
struct HomeAlbumListForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::HomeAlbumList)
    QML_NAMED_ELEMENT(HomeAlbumList)
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ARTISTINFOSOURCE)
/// The information about one artist for its page. The page makes the object and gives it the session. The class is a Rust object.
struct ArtistInfoSourceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::ArtistInfoSource)
    QML_NAMED_ELEMENT(ArtistInfoSource)
};
#else
/// The information about one artist for its page. The page makes the object and gives it the session.
struct ArtistInfoSourceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ArtistInfoSource)
    QML_NAMED_ELEMENT(ArtistInfoSource)
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYHISTORYMODEL)
/// The list of the plays for the page "History". The page makes the object and gives it the session. The class is a Rust object that
/// reads through the core.
struct PlayHistoryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::PlayHistoryCoreModel)
    QML_NAMED_ELEMENT(PlayHistoryModel)
};
#else
/// The list of the plays for the page "History". The page makes the object and gives it the session. The class is a Rust object.
struct PlayHistoryModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlayHistoryModel)
    QML_NAMED_ELEMENT(PlayHistoryModel)
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LIBRARYSERVICE)
/// The cache of the library. The class is a Rust object. It only tells the models that the cache changed.
struct LibraryServiceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::LibraryService)
    QML_ANONYMOUS
};
#else
struct LibraryServiceForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::LibraryService)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACK)
/// The playback object is the Rust object. QML sees it as the singleton "Player".
struct PlaybackRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Playback)
    QML_NAMED_ELEMENT(Player)
    QML_SINGLETON

public:
    /// The application makes the Rust playback object and sets it here before it loads the QML.
    inline static Araeplay::Rust::Playback *instance = nullptr;

    static Araeplay::Rust::Playback *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ playback object stays for the C++ glue that is not ported yet. It is not in QML.
struct PlaybackForeign {
    inline static Araeplay::Playback *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACKCONTROLLER)
/// The playback controller belongs to the playback object. The class is a Rust object.
struct PlaybackControllerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::PlaybackController)
    QML_ANONYMOUS
};
#else
struct PlaybackControllerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackController)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_EQUALIZER)
/// The equalizer belongs to the playback object. The class is a Rust object.
struct EqualizerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Equalizer)
    QML_ANONYMOUS
};
#else
struct EqualizerForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Equalizer)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_REPLAYGAIN)
/// The ReplayGain options belong to the playback object. The class is a Rust object.
struct ReplayGainForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::ReplayGain)
    QML_ANONYMOUS
};
#else
struct ReplayGainForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::ReplayGain)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYQUEUEMODEL)
/// The queue is not made in QML. The class is a Rust object. QML sees the enum "RepeatMode" through the shim PlayQueueModelEnums.
struct PlayQueueModelRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::PlayQueueModel)
    QML_NAMED_ELEMENT(PlayQueue)
    QML_UNCREATABLE("The play queue belongs to the playback object.")
    QML_EXTENDED(Araeplay::PlayQueueModelEnums)
};
#else
/// The queue is not made in QML. The name gives QML the enum of the repeat modes.
struct PlayQueueModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlayQueueModel)
    QML_NAMED_ELEMENT(PlayQueue)
    QML_UNCREATABLE("The play queue belongs to the playback object.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_QUEUESCHEDULE)
/// The times of the queue belong to the playback object. The class is a Rust object.
struct QueueScheduleForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::QueueSchedule)
    QML_ANONYMOUS
};
#else
struct QueueScheduleForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::QueueSchedule)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_QUEUESHARING)
/// The queue sharing belongs to the playback object. The class is a Rust object; its enums come from the Rust class.
struct QueueSharingForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::QueueSharing)
    QML_NAMED_ELEMENT(QueueSharing)
    QML_UNCREATABLE("The queue sharing belongs to the playback object.")
};
#else
/// The enums of the state and the modes are used in QML.
struct QueueSharingForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::QueueSharing)
    QML_NAMED_ELEMENT(QueueSharing)
    QML_UNCREATABLE("The queue sharing belongs to the playback object.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACKMODES)
/// The play modes are not made in QML. The class is a Rust object. QML sees the enum "ShuffleStyle" through the shim PlaybackModesEnums.
struct PlaybackModesRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::PlaybackModes)
    QML_NAMED_ELEMENT(PlaybackModes)
    QML_UNCREATABLE("The play modes belong to the play queue.")
    QML_EXTENDED(Araeplay::PlaybackModesEnums)
};
#else
/// The play modes are not made in QML. The name gives QML the enum of the shuffle styles.
struct PlaybackModesForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::PlaybackModes)
    QML_NAMED_ELEMENT(PlaybackModes)
    QML_UNCREATABLE("The play modes belong to the play queue.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ANNOTATIONS)
/// The marks of the library items. The class is a Rust object; the engine makes it, as the C++ class.
struct AnnotationsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Annotations)
    QML_NAMED_ELEMENT(Annotations)
    QML_SINGLETON

public:
    /// The application makes the Rust annotations object and sets it here before it loads the QML.
    inline static Araeplay::Rust::Annotations *instance = nullptr;

    static Araeplay::Rust::Annotations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct AnnotationsForeign {
    inline static Araeplay::Annotations *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINE)
/// The offline cache for the user interface. The class is a Rust QObject; the application makes it and sets it here before it loads the
/// QML. QML sees the enums "Kind", "ItemState", and "Problem" through the shim OfflineControllerEnums.
struct OfflineRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::OfflineController)
    QML_NAMED_ELEMENT(Offline)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::OfflineControllerEnums)

public:
    inline static Araeplay::Rust::OfflineController *instance = nullptr;

    static Araeplay::Rust::OfflineController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue. This struct has no registration: QML sees the Rust object only.
struct OfflineForeign {
    inline static Araeplay::OfflineController *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINEPINSMODEL)
/// The list of the pins belongs to the offline object.
struct OfflinePinsModelRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::OfflinePinsModel)
    QML_ANONYMOUS
};
#else
/// The list of the pins belongs to the offline object.
struct OfflinePinsModelForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::OfflinePinsModel)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINEMODE)
/// The offline mode belongs to the backend. QML sees the enum "State" through the shim OfflineModeEnums.
struct OfflineModeForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::OfflineMode)
    QML_NAMED_ELEMENT(OfflineMode)
    QML_UNCREATABLE("The offline mode belongs to the session.")
    QML_EXTENDED(Araeplay::OfflineModeEnums)
};
#else
/// The offline mode belongs to the session. The name gives QML the enum of the states.
struct OfflineModeForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::OfflineMode)
    QML_NAMED_ELEMENT(OfflineMode)
    QML_UNCREATABLE("The offline mode belongs to the session.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_WRITEQUEUE)
/// The queue of the writes belongs to the backend. QML reads the number of writes that wait.
struct WriteQueueForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::WriteQueue)
    QML_ANONYMOUS
};
#else
/// The queue of the writes belongs to the session. QML reads the number of writes that wait.
struct WriteQueueForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::WriteQueue)
    QML_ANONYMOUS
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYLISTS)
/// The playlists of the server. The class is a Rust object; the engine makes it, as the C++ class.
struct PlaylistsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Playlists)
    QML_NAMED_ELEMENT(Playlists)
    QML_SINGLETON

public:
    /// The application makes the Rust playlists object and sets it here before it loads the QML.
    inline static Araeplay::Rust::Playlists *instance = nullptr;

    static Araeplay::Rust::Playlists *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct PlaylistsForeign {
    inline static Araeplay::Playlists *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_BOOKMARKS)
/// The bookmarks of the user. The class is a Rust list model; the engine makes it, as the C++ class.
struct BookmarksRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Bookmarks)
    QML_NAMED_ELEMENT(Bookmarks)
    QML_SINGLETON

public:
    /// The application makes the Rust bookmarks object and sets it here before it loads the QML.
    inline static Araeplay::Rust::Bookmarks *instance = nullptr;

    static Araeplay::Rust::Bookmarks *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct BookmarksForeign {
    inline static Araeplay::Bookmarks *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_RADIO)
/// The internet radio stations. The class is a Rust list model; the engine makes it, as the C++ class.
struct RadioRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::RadioStations)
    QML_NAMED_ELEMENT(Radio)
    QML_SINGLETON

public:
    /// The application makes the Rust radio object and sets it here before it loads the QML.
    inline static Araeplay::Rust::RadioStations *instance = nullptr;

    static Araeplay::Rust::RadioStations *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct RadioForeign {
    inline static Araeplay::RadioStations *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LISTENINGSTATS)
/// The listening statistics of the user. The class is a Rust object; the engine makes it, as the C++ class.
struct ListeningStatsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::ListeningStats)
    QML_NAMED_ELEMENT(ListeningStats)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::ListeningStatsEnums)

public:
    /// The application makes the statistics and sets it here before it loads the QML.
    inline static Araeplay::Rust::ListeningStats *instance = nullptr;

    static Araeplay::Rust::ListeningStats *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct ListeningStatsForeign {
    inline static Araeplay::ListeningStats *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SCROBBLER)
/// The scrobbling switch and the private mode. The class is a Rust QObject; the engine makes it, as the C++ class.
struct ScrobblerRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Scrobbler)
    QML_NAMED_ELEMENT(Scrobbler)
    QML_SINGLETON

public:
    /// The application makes the Rust scrobbler and sets it here before it loads the QML.
    inline static Araeplay::Rust::Scrobbler *instance = nullptr;

    static Araeplay::Rust::Scrobbler *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct ScrobblerForeign {
    inline static Araeplay::Scrobbler *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SLEEPTIMER)
/// The sleep timer. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct SleepTimerRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::SleepTimer)
    QML_NAMED_ELEMENT(SleepTimer)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::SleepTimerEnums)

public:
    inline static Araeplay::Rust::SleepTimer *instance = nullptr;

    static Araeplay::Rust::SleepTimer *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue. This struct has no registration: QML sees the Rust object only.
struct SleepTimerForeign {
    inline static Araeplay::SleepTimer *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LYRICS)
/// The lyrics of the song that plays. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct LyricsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::LyricsController)
    QML_NAMED_ELEMENT(Lyrics)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::LyricsController *instance = nullptr;

    static Araeplay::Rust::LyricsController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the settings. This struct has no registration: QML sees the Rust object only.
struct LyricsForeign {
    inline static Araeplay::LyricsController *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_TRAYICON)
/// The system tray icon. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct TrayRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::TrayIcon)
    QML_NAMED_ELEMENT(Tray)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::TrayIcon *instance = nullptr;

    static Araeplay::Rust::TrayIcon *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct TrayIconForeign {
    inline static Araeplay::TrayIcon *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
/// The global shortcuts of the desktop. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct GlobalShortcutsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::GlobalShortcuts)
    QML_NAMED_ELEMENT(Shortcuts)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::GlobalShortcuts *instance = nullptr;

    static Araeplay::Rust::GlobalShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct GlobalShortcutsForeign {
    inline static Araeplay::GlobalShortcuts *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSHORTCUTS)
/// The shortcuts of the windows. The class is a Rust object. main.cpp makes it with makeAppShortcuts (src/ui/shim/shortcutparts.h).
struct AppShortcutsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::AppShortcuts)
    QML_NAMED_ELEMENT(AppShortcuts)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::AppShortcuts *instance = nullptr;

    static Araeplay::Rust::AppShortcuts *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct AppShortcutsForeign {
    inline static Araeplay::AppShortcuts *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SEARCH)
/// The search of the library. The class is a Rust object; the engine makes it, as the C++ class.
struct SearchRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::Search)
    QML_NAMED_ELEMENT(Search)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::SearchEnums)

public:
    /// The application makes the search and sets it here before it loads the QML.
    inline static Araeplay::Rust::Search *instance = nullptr;

    static Araeplay::Rust::Search *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct SearchForeign {
    inline static Araeplay::Search *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DISCORD)
/// The Discord settings and connection state. The class is a Rust object; the application makes it and sets it here before it loads the QML.
struct DiscordRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::DiscordController)
    QML_NAMED_ELEMENT(Discord)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::DiscordController *instance = nullptr;

    static Araeplay::Rust::DiscordController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue. This struct has no registration: QML sees the Rust object only.
struct DiscordForeign {
    inline static Araeplay::DiscordController *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISER)
/// The visualiser settings and data. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct VisualiserRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::VisualiserController)
    QML_NAMED_ELEMENT(Visualiser)
    QML_SINGLETON
    QML_EXTENDED(Araeplay::VisualiserEnums)

public:
    inline static Araeplay::Rust::VisualiserController *instance = nullptr;

    static Araeplay::Rust::VisualiserController *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue. This struct has no registration: QML sees the Rust object only.
struct VisualiserForeign {
    inline static Araeplay::VisualiserController *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISERITEM)
/// The drawing item of the visualiser. The class is a Rust QQuickItem. The C++ class has no registration in this mode.
struct VisualiserItemRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::VisualiserItem)
    QML_NAMED_ELEMENT(VisualiserItem)
};
#else
struct VisualiserItemForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::VisualiserItem)
    QML_NAMED_ELEMENT(VisualiserItem)
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DYNAMICTHEME)
/// The colours from the cover of the song. The class is a Rust QObject; the application makes it and sets it here before it loads the QML.
struct DynamicThemeRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::DynamicTheme)
    QML_NAMED_ELEMENT(DynamicTheme)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::DynamicTheme *instance = nullptr;

    static Araeplay::Rust::DynamicTheme *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the tests. This struct has no registration: QML sees the Rust object only.
struct DynamicThemeForeign {
    inline static Araeplay::DynamicTheme *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSETTINGS)
/// The persistent settings of the application. The class is a Rust object; the application makes it and sets it here before it loads the QML.
struct AppSettingsRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::AppSettings)
    QML_NAMED_ELEMENT(AppSettings)
    QML_SINGLETON

public:
    /// The application makes the Rust settings object and sets it here before it loads the QML.
    inline static Araeplay::Rust::AppSettings *instance = nullptr;

    static Araeplay::Rust::AppSettings *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue and the fixture of the tests. This struct has no registration: QML sees the Rust object only.
struct AppSettingsForeign {
    inline static Araeplay::AppSettings *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_STREAMFORMAT)
/// The texts about audio streams. The class is a Rust object. The engine makes it.
struct StreamFormatForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::StreamFormat)
    QML_NAMED_ELEMENT(StreamFormat)
    QML_SINGLETON
};
#else
/// The texts about audio streams. The engine makes the object.
struct StreamFormatForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::StreamFormat)
    QML_NAMED_ELEMENT(StreamFormat)
    QML_SINGLETON
};
#endif

/// The sort order of a list. A page sets it from a JavaScript object: `sort: ({field: "name", descending: false})`.
/// The value type stays C++ in both modes (src/ui/shim/sortspec.h).
struct SortSpecForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SortSpec)
    QML_VALUE_TYPE(sortSpec)
    QML_STRUCTURED_VALUE
};

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SORTOPTIONS)
/// The fields, texts, and rules of the sort orders. The class is a thin shim (src/ui/shim/sortoptions.h) over the Rust rules.
struct SortOptionsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::SortOptions)
    QML_NAMED_ELEMENT(SortOptions)
    QML_SINGLETON
};
#else
/// The fields, texts, and rules of the sort orders. The engine makes the object.
struct SortOptionsForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::SortOptions)
    QML_NAMED_ELEMENT(SortOptions)
    QML_SINGLETON
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPPLAYBACK)
/// The group playing object belongs to the playback object. The class is a Rust object. QML sees the enum "Role" through the shim
/// GroupPlaybackEnums.
struct GroupPlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::GroupPlayback)
    QML_NAMED_ELEMENT(GroupPlayback)
    QML_EXTENDED(Araeplay::GroupPlaybackEnums)
    QML_UNCREATABLE("The group belongs to the playback object.")
};
#else
/// The group playing object belongs to the playback object. The name gives QML the enum of the roles.
struct GroupPlaybackForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupPlayback)
    QML_NAMED_ELEMENT(GroupPlayback)
    QML_UNCREATABLE("The group belongs to the playback object.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPBROWSER)
/// The list of the groups on the network belongs to the group object. The class is a Rust list model. QML sees the enum "Availability"
/// through the shim GroupBrowserEnums.
struct GroupBrowserForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::GroupBrowser)
    QML_NAMED_ELEMENT(GroupBrowser)
    QML_EXTENDED(Araeplay::GroupBrowserEnums)
    QML_UNCREATABLE("The browser belongs to the group object.")
};
#else
/// The list of the groups on the network belongs to the group object. The name gives QML the enum of the availability.
struct GroupBrowserForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupBrowser)
    QML_NAMED_ELEMENT(GroupBrowser)
    QML_UNCREATABLE("The browser belongs to the group object.")
};
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPMODE)
// S23: the Rust class of GroupMode replaces the C++ class here.
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPNOTIFIER)
/// The notifier of the group events. The Rust object is the QML singleton "GroupNotifier"; the application makes it and sets it here.
struct GroupNotifierRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::GroupNotifier)
    QML_NAMED_ELEMENT(GroupNotifier)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::GroupNotifier *instance = nullptr;

    static Araeplay::Rust::GroupNotifier *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};

/// The C++ class stays for the C++ glue. This struct has no registration: QML sees the Rust object only.
struct GroupNotifierForeign {
    inline static Araeplay::GroupNotifier *instance = nullptr;
};
#else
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
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPTEXT)
/// The texts about a group. The Rust object is the QML singleton "GroupText"; the application makes it and sets it here.
struct GroupTextRustForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::Rust::GroupText)
    QML_NAMED_ELEMENT(GroupText)
    QML_SINGLETON

public:
    inline static Araeplay::Rust::GroupText *instance = nullptr;

    static Araeplay::Rust::GroupText *create(QQmlEngine *, QJSEngine *)
    {
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
        return instance;
    }
};
#else
/// The texts about a group. The engine makes the object.
struct GroupTextForeign {
    Q_GADGET
    QML_FOREIGN(Araeplay::GroupText)
    QML_NAMED_ELEMENT(GroupText)
    QML_SINGLETON
};
#endif
