# SPDX-License-Identifier: GPL-3.0-or-later
# Define one test of the user interface. The test uses the QML module of the application and the fake server.
# The test is not defined with flutterplay_add_test(): the QML module needs the keyword form of target_link_libraries(),
# and ecm_add_test() uses the plain form.
# SOURCE names a source file in another folder. The default is "<name>.cpp" in this folder.
function(flutterplay_add_ui_test name)
    cmake_parse_arguments(ARG "" "SOURCE" "" ${ARGN})
    if(NOT ARG_SOURCE)
        set(ARG_SOURCE ${name}.cpp)
    endif()
    add_executable(${name} ${ARG_SOURCE})
    flutterplay_link_app_qml(${name})
    target_link_libraries(${name} PRIVATE
        Flutterplay::testing
        Flutterplay::integration
        Qt6::Test
        Qt6::Widgets
        KF6::I18n
        KF6::I18nQml
        KF6::IconThemes)
    add_test(NAME ${name} COMMAND ${name})
    set_tests_properties(${name} PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent;XDG_CONFIG_HOME=${CMAKE_CURRENT_BINARY_DIR}/test-xdg/${name}/config;XDG_DATA_HOME=${CMAKE_CURRENT_BINARY_DIR}/test-xdg/${name}/data;XDG_CACHE_HOME=${CMAKE_CURRENT_BINARY_DIR}/test-xdg/${name}/cache")
endfunction()

# The contract of each QML type: the registered type has the members of its file in src/ui/autotests/contracts.
flutterplay_add_ui_test(tst_qmlcontract)
target_compile_definitions(tst_qmlcontract PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# Backend and its parts (crate flutterplay_desktop, src/backend.rs). The core runs on the fake server.
flutterplay_add_ui_test(tst_backend)
target_compile_definitions(tst_backend PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# StreamFormat and SortOptions (crate flutterplay_desktop, modules stream_format and sort_options).
flutterplay_add_ui_test(tst_streamformat)
target_compile_definitions(tst_streamformat PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_librarymodel)
flutterplay_add_ui_test(tst_homealbumlist)
target_compile_definitions(tst_homealbumlist PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_artistinfosource)
target_compile_definitions(tst_artistinfosource PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_search)
target_compile_definitions(tst_search PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_listeningstats)
target_compile_definitions(tst_listeningstats PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_coverprovider)
flutterplay_add_ui_test(tst_playhistorymodel)
flutterplay_add_ui_test(tst_equalizerobject)
target_compile_definitions(tst_equalizerobject PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_replaygainobject)
target_compile_definitions(tst_replaygainobject PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
target_compile_definitions(tst_playhistorymodel PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_sortoptions)
target_compile_definitions(tst_sortoptions PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The texts of the offline cache from the Rust rules (S25).
flutterplay_add_ui_test(tst_offlineerrortext)
flutterplay_add_ui_test(tst_offlinesettingsstore)

# OfflineController and OfflinePinsModel (crate flutterplay_desktop, src/offline.rs), with their contracts.
flutterplay_add_ui_test(tst_offlinecontroller)
target_compile_definitions(tst_offlinecontroller PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The stored settings, the covers, and the stored lyrics of the offline cache in the Rust program.
flutterplay_add_ui_test(tst_offlineglue)

# The offline mode in the application (the state, the gate, the writes, the rules of the player).
flutterplay_add_ui_test(tst_offlinemodeapp)

# The playback from the offline cache with the scripted player (the log of its URLs).
flutterplay_add_ui_test(tst_playbackoffline)

# AppShortcuts (crate flutterplay_desktop, src/app_shortcuts.rs), and its contract.
flutterplay_add_ui_test(tst_appshortcuts)
target_compile_definitions(tst_appshortcuts PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# AppSettings (crate flutterplay_desktop, src/app_settings.rs), and its contract.
flutterplay_add_ui_test(tst_appsettings)
target_compile_definitions(tst_appsettings PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The cross test of KConfig and the Rust settings objects (rust/crates/flutterplay-settings/tests/golden).
flutterplay_add_ui_test(tst_settingsgolden)
target_compile_definitions(tst_settingsgolden PRIVATE
    FLUTTERPLAY_SETTINGS_GOLDEN_DIR="${CMAKE_SOURCE_DIR}/rust/crates/flutterplay-settings/tests/golden")

# PlaybackModes (crate flutterplay_desktop, src/playback_modes.rs), with its contract.
flutterplay_add_ui_test(tst_playbackmodes)
target_compile_definitions(tst_playbackmodes PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The view of the play queue (crate flutterplay_desktop, src/play_queue_model.rs). The feed of the tests is the test hook in testing.rs.
flutterplay_add_ui_test(tst_playqueuemodel)
target_compile_definitions(tst_playqueuemodel PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The view of the playback (crate flutterplay_desktop, src/playback_controller.rs), with the omit list of its contract.
flutterplay_add_ui_test(tst_playbackcontroller)
target_compile_definitions(tst_playbackcontroller PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# Playback (crate flutterplay_desktop, src/playback.rs), with its omit list of the contract.
flutterplay_add_ui_test(tst_playback)
flutterplay_add_ui_test(tst_annotations)
target_compile_definitions(tst_annotations PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_playlists)
target_compile_definitions(tst_playlists PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_bookmarks)
target_compile_definitions(tst_bookmarks PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_radiostations)
target_compile_definitions(tst_radiostations PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_scrobbler)
target_compile_definitions(tst_scrobbler PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_sleeptimer)
flutterplay_add_ui_test(tst_queueschedule)
target_compile_definitions(tst_queueschedule PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
flutterplay_add_ui_test(tst_queuesharing)
target_compile_definitions(tst_queuesharing PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
target_compile_definitions(tst_sleeptimer PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
# DiscordController (crate flutterplay_desktop, src/discord.rs), and its contract.
flutterplay_add_ui_test(tst_discordcontroller)
target_compile_definitions(tst_discordcontroller PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
# VisualiserController (crate flutterplay_desktop, src/visualiser.rs), and its contract.
flutterplay_add_ui_test(tst_visualisercontroller)
target_compile_definitions(tst_visualisercontroller PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
# The Rust rules of the visualiser triangles (crate flutterplay_desktop, src/visualiser_geometry.rs).
flutterplay_add_ui_test(tst_visualisergeometry)
# VisualiserItem (crate flutterplay_desktop, src/visualiser_item.rs), with its contract. The item is rendered with OpenGL.
flutterplay_add_ui_test(tst_visualiseritem)
target_compile_definitions(tst_visualiseritem PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
# A measurement of the CPU time of the visualiser with a real mpv player. It skips unless FLUTTERPLAY_COST is set.
flutterplay_add_ui_test(tst_visualisercost)
# The Rust lyrics object (S17). The window cases stop at the window steps (slice S29).
flutterplay_add_ui_test(tst_lyricscontroller)
target_compile_definitions(tst_lyricscontroller PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
# The Rust dynamic theme object (S17).
flutterplay_add_ui_test(tst_dynamictheme)
target_compile_definitions(tst_dynamictheme PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
target_compile_definitions(tst_playback PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# Renders every page of the application offscreen. With FLUTTERPLAY_SHOT_DIR set, the test also saves the images.
flutterplay_add_ui_test(tst_uirender)

# Acts as a user does: key presses and clicks in the window, and the navigation between pages.
flutterplay_add_ui_test(tst_uinavigation)

# The action "Play similar" in the menus of a song and of an artist, on the page of an artist, and in the menu of the bar.
flutterplay_add_ui_test(tst_uisimilar)

# The page "History": the groups of a day, the sort control, play, clear, and the offline mode.
flutterplay_add_ui_test(tst_uihistory)

# The Statistics page: periods, summary cards, daily bar chart, top lists, and navigation.
flutterplay_add_ui_test(tst_uistats)

# The artist info on the page of an artist: the biography, the links, the similar artists, and the option that turns them on.
flutterplay_add_ui_test(tst_uiartistinfo)

# The Home page: the rows of albums, the cache, and the offline mode.
flutterplay_add_ui_test(tst_uihome)

# The sort control of the lists.
flutterplay_add_ui_test(tst_uisort)

# The speed button and its popup.
flutterplay_add_ui_test(tst_uispeed)

# The colours from the cover art of the song that plays.
flutterplay_add_ui_test(tst_uidynamictheme)

# The links on the names of artists, albums, and songs.
flutterplay_add_ui_test(tst_uilinks)

# Counts the requests for cover images while the layout changes.
flutterplay_add_ui_test(tst_uicoverrequests)

# The settings window: the pages of the categories and their options.
flutterplay_add_ui_test(tst_uisettings)

# Configurable in-app and global shortcuts.
flutterplay_add_ui_test(tst_uishortcuts)

# The mini player: the window, its state, its controls, and its images.
flutterplay_add_ui_test(tst_uiminiplayer)

# The group interface: the page, the dialogs, the bar, and the queue in a group. A second device runs in the same process.
flutterplay_add_ui_test(tst_uigroup)

# The dialogs of Kirigami that the pages make: none of them makes a binding loop.
flutterplay_add_ui_test(tst_uidialogs)

# The layout of every page at different window widths: no item reaches beyond the window.
flutterplay_add_ui_test(tst_uilayout)

# The sidebar shows each entry once at every window width.
flutterplay_add_ui_test(tst_uisidebar)

# The dividers between the columns: the sidebars, the side panel, and the pages. Resizing, the saved width, and the layout at the limits.
flutterplay_add_ui_test(tst_uidividers)

# The side panel: resizing, the saved width, the tabs, and a guard against a width loop.
flutterplay_add_ui_test(tst_uipanel)

# The module "Lyrics" of the side panel: the lookup, the display, the seek, and the follow of the position.
flutterplay_add_ui_test(tst_uilyrics)

# The queue: the times, the clock times, the covers of the rows, and the cover of a song in a group.
flutterplay_add_ui_test(tst_uiqueue)

# The playlists: owned and shared playlists, creating, renaming, deleting, reordering, and code import.
flutterplay_add_ui_test(tst_uiplaylists)

# The mouse wheel moves the lists and the grids by the same distance as the system setting says.
flutterplay_add_ui_test(tst_uiwheel)

# The start of an album and the change of a song: the timeline from the request to the first audio, and the stalls of the event loop.
flutterplay_add_ui_test(tst_uistart)

# The offline interface: the menu items, the page action, the folder dialog, and the state icons.
flutterplay_add_ui_test(tst_uioffline)

# The strip of the visualiser in the bar and its settings page.
flutterplay_add_ui_test(tst_uivisualiser)

# The submenu, custom dialog, badge, tooltip, and group states of the sleep timer.
flutterplay_add_ui_test(tst_uisleeptimer)

# The bookmarks page, dialog, playback mode menu item, and offline states.
flutterplay_add_ui_test(tst_uibookmarks)

# The radio page, dialog, playback, and bar guards.
flutterplay_add_ui_test(tst_uiradio)

# The helpers of the Rust UI objects (crate flutterplay_desktop, module qt_support) with the real Qt: a list model that applies the changes of the core,
# the queue of one pending change, the enum names, and the maps of songs, albums, and artists. The probe objects have their own small QML module,
# registered as the application module is (QML_FOREIGN in a header).
add_library(flutterplay_probeqml STATIC)
ecm_add_qml_module(flutterplay_probeqml
    URI local.arae.flutterplay.probe
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/local/arae/flutterplay/probe
    GENERATE_PLUGIN_SOURCE)
target_sources(flutterplay_probeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/probe/probetypes.h)
target_include_directories(flutterplay_probeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/probe ${CMAKE_SOURCE_DIR}/src)
ecm_target_qml_sources(flutterplay_probeqml SOURCES ${CMAKE_CURRENT_SOURCE_DIR}/probe/EnumProbe.qml)
target_link_libraries(flutterplay_probeqml PUBLIC flutterplay_desktop Qt6::Quick Qt6::Qml)

ecm_add_test(tst_rustprobe.cpp
    TEST_NAME tst_rustprobe
    LINK_LIBRARIES Qt6::Test Qt6::Quick flutterplay_probeqml flutterplay_probeqmlplugin)
target_include_directories(tst_rustprobe PRIVATE ${CMAKE_SOURCE_DIR}/src)
set_tests_properties(tst_rustprobe PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# GroupText (crate flutterplay_desktop, module group_text).
flutterplay_add_ui_test(tst_grouptext)
target_compile_definitions(tst_grouptext PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The list model of the groups on the network (crate flutterplay_desktop, module group_browser). The feed of the test is the hook in testing.rs.
flutterplay_add_ui_test(tst_groupbrowser)
target_compile_definitions(tst_groupbrowser PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# GroupNotifier (crate flutterplay_desktop, module group_notifier). The events come from the hooks in testing.rs.
flutterplay_add_ui_test(tst_groupnotifier)
target_compile_definitions(tst_groupnotifier PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The three list models of a group (crate flutterplay_desktop, modules group_members_model, group_queue_model, group_suggestions_model).
flutterplay_add_ui_test(tst_groupmodels)
target_compile_definitions(tst_groupmodels PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The Rust object GroupPlayback (crate flutterplay_desktop, module group_playback): the properties, the signals, and the contract.
flutterplay_add_ui_test(tst_groupplayback)
target_compile_definitions(tst_groupplayback PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")

# The group device glue tests (crate flutterplay_desktop).
flutterplay_add_ui_test(tst_groupglue)

# MprisLink, Notifier, and WindowActivity (S18).
flutterplay_add_ui_test(tst_mpris)
target_link_libraries(tst_mpris PRIVATE Qt6::DBus)
flutterplay_add_ui_test(tst_notifier)
target_link_libraries(tst_notifier PRIVATE Qt6::DBus)
flutterplay_add_ui_test(tst_windowactivity)

# TrayIcon and CloseToTray (S19).
flutterplay_add_ui_test(tst_trayicon)
target_compile_definitions(tst_trayicon PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
target_link_libraries(tst_trayicon PRIVATE Qt6::DBus)

# GlobalShortcuts (S20).
flutterplay_add_ui_test(tst_globalshortcuts)
target_compile_definitions(tst_globalshortcuts PRIVATE FLUTTERPLAY_CONTRACT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/contracts")
target_link_libraries(tst_globalshortcuts PRIVATE Qt6::DBus)
