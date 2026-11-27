# SPDX-License-Identifier: GPL-3.0-or-later
# Small C++ parts that the Rust UI objects need and that Rust cannot do. They hold no logic.
#  - notifier.{h,cpp}: the Qt calls of the Rust objects Notifier and WindowActivity (focus window, test senders).
#  - traywindow.{h,cpp}: the Qt window tracking helpers of the Rust object TrayIcon. The crate flutterplay_desktop compiles it (build.rs).
#  - closetotray.{h,cpp}: the Qt close guard event filter using Flutterplay::Rust::CloseToTrayGuard. Compiled by flutterplay_appqml.
#  - texts.cpp: the translated texts (KLocalizedString) for the Rust objects (Backend, Notifier, TrayIcon).
#  - offlinetexts.{h,cpp}: the translated texts of the offline cache (the numbers come from the Rust rules in offline_text.rs).
#  - offlinecontrollerparts.{h,cpp}: the format of sizes and the texts of the pin list and of the states of the Rust object Offline.
#  - offlineparts.{h,cpp}: the make of the list of the pins. The crate flutterplay_desktop compiles it (build.rs).
#  - offlinesettingsstore.h: the interface of the stored offline settings (header only; the glue has the implementation).
#  - listtexts.cpp: the translated texts of the sort menus and of the stream texts.
#  - records.{h,cpp}: the makers of the record gadgets (Album, Artist, Song, Genre, Playlist) from their fields.
#  - liststats.{h,cpp}: the local start of a period, the duration text, and the makers of the statistics gadgets.
#  - sortoptions.{h,cpp}: the QObject SortOptions. A thin shim: the crate flutterplay_desktop compiles it (build.rs), because it calls the Rust functions.
#  - sortspec.h: the C++ value type sortSpec (data only, see the header).
#  - streamformat.h: the field getters of Song and StreamInfo for the Rust object StreamFormat (header only).
#  - enums.h: the enum names that QML sees (header only; used by src/ui/qmltypes.h).
#  - groupmode.h and groupdata.h: the plain group types and enums (header only; used by group/ headers, ui/shim/groupmeta.h, and src/ui/qmltypes.h).
#  - recordsdata.h, streaminfo.h, liststatsdata.h: the plain data gadgets and enums (used by core/ headers and the shims).
#  - starttrace.{h,cpp}: the song start trace.
#  - groupsynclog.{h,cpp}: the Qt log of the group sync trace (category flutterplay.group.sync). The crate flutterplay_desktop compiles it (build.rs).
#  - shortcuts.{h,cpp}: the Qt calls of the Rust object AppShortcuts (key sequences, labels, the row map).
#  - shortcutfile.{h,cpp} and shortcutstore.h: the group "Shortcuts" of the settings file, as the Rust object reads it.
#  - visualiserfile.{h,cpp} and visualiserstore.h: the group "Visualiser" of the settings file, the colour parser, and the style names of the Rust object VisualiserController.
#  - discordfile.{h,cpp}, discordstore.h, and discordparts.h: the group "Discord" of the settings file and the maker of the Rust object DiscordController.
#  - quickitemtypes.h: plain names for two nested types of QQuickItem (header only; the crate flutterplay_desktop includes it).
#  - trianglenode.{h,cpp}: the scene graph node of the Rust item VisualiserItem. The crate flutterplay_desktop compiles it (build.rs).
#  - visualiserparts.h: the make of VisualiserController with its file (inline; the application and the tests include it).
#  - shortcutparts.h: the make of AppShortcuts with its file (inline; the application and the tests include it).
#  - backendparts.cpp: the make of the parts of Backend. The crate flutterplay_desktop compiles it itself, because it needs the header that cxx-qt writes.
#  - annotations.{h,cpp}: the item values of a QVariant and the texts of the errors of the Rust object Annotations.
#  - playlists.{h,cpp}: the texts of the events of the Rust object Playlists, the clipboard, and the song id of a value.
#  - bookmarks.{h,cpp}: the texts of the Rust object Bookmarks (offline, saved, deleted).
#  - radio.{h,cpp}: the texts of the Rust object RadioStations and the QVariant of a station.
#  - scrobbler.{h,cpp}: the text of a storage failure of the Rust object Scrobbler.
#  - sleeptimer.{h,cpp}: the texts of the Rust object SleepTimer (the badge, the status line).
#  - lyrics.h: the declarations of the makers of the Rust object LyricsController. lyricsparts.cpp is compiled by the crate.
#  - dynamictheme.{h,cpp}: the Qt parts of the Rust object DynamicTheme (cover colour, scheme writer). Compiled by the crate.
#  - queueschedule.{h,cpp}: the clock and the texts of the Rust object QueueSchedule.
#  - queuesharing.{h,cpp}: the texts of the Rust object QueueSharing.
#  - grouptexts.{h,cpp}: the texts of the Rust objects GroupText and GroupNotifier (the msgids of ui/glue/grouptext.cpp).
#  - notificationsender.h and windowstate.h: pure test interfaces (NotificationSender, WindowState) for Notifier and GroupNotifier.
#  - windowactions.{h,cpp}: the Qt window show/activate helper (showAndActivate).
#  - playback.{h,cpp}: the texts, the song values, the trace and the quit of the Rust object Playback. playbackparts.cpp (the makers of its children) is compiled by the crate.
flutterplay_add_module(shim
    SOURCES
        texts.cpp
        listtexts.cpp
        records.cpp
        shortcuts.cpp
        shortcutfile.cpp
        visualiserfile.cpp
        discordfile.cpp
        liststats.cpp
        equalizertexts.cpp
        playback.cpp
        annotations.cpp
        playlists.cpp
        bookmarks.cpp
        radio.cpp
        scrobbler.cpp
        sleeptimer.cpp
        queueschedule.cpp
        queuesharing.cpp
        grouptexts.cpp
        notifier.cpp
        windowactions.cpp
        offlinetexts.cpp
        offlinecontrollerparts.cpp
        starttrace.cpp
        apierror.h
        writekind.h
        recordsdata.h
        streaminfo.h
        sortspec.h
        liststatsdata.h
        groupdata.h
        groupmode.h
    PUBLIC_LIBS
        Qt6::Core
        Qt6::Gui
        Qt6::Quick
        KF6::ConfigCore
        KF6::CoreAddons
        KF6::I18n)
