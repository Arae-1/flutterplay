# SPDX-License-Identifier: GPL-3.0-or-later
# Define one test of the user interface. The test uses the QML module of the application and the fake server.
# The test is not defined with araeplay_add_test(): the QML module needs the keyword form of target_link_libraries(),
# and ecm_add_test() uses the plain form.
# SOURCE names a source file in another folder. The default is "<name>.cpp" in this folder.
function(araeplay_add_ui_test name)
    cmake_parse_arguments(ARG "" "SOURCE" "" ${ARGN})
    if(NOT ARG_SOURCE)
        set(ARG_SOURCE ${name}.cpp)
    endif()
    add_executable(${name} ${ARG_SOURCE})
    araeplay_link_app_qml(${name})
    target_link_libraries(${name} PRIVATE
        Araeplay::testing
        Araeplay::integration
        Qt6::Test
        Qt6::Widgets
        KF6::I18n
        KF6::I18nQml
        KF6::IconThemes)
    add_test(NAME ${name} COMMAND ${name})
    set_tests_properties(${name} PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
endfunction()

# The contract of each QML type: the registered type has the members of its file in src/ui/glue/autotests/contracts. The source is with the tests of the glue.
araeplay_add_ui_test(tst_qmlcontract SOURCE ${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/tst_qmlcontract.cpp)
target_compile_definitions(tst_qmlcontract PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_session to the Rust object Backend and its parts (crate araeplay_desktop, src/backend.rs). The core runs on the fake server.
araeplay_add_ui_test(tst_backend_rs)
target_compile_definitions(tst_backend_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The ports of the StreamFormat test and the SortOptions contract to the Rust objects (crate araeplay_desktop, modules stream_format and sort_options).
araeplay_add_ui_test(tst_streamformat_rs)
target_compile_definitions(tst_streamformat_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_librarymodel_rs)
araeplay_add_ui_test(tst_homealbumlist_rs)
target_compile_definitions(tst_homealbumlist_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_artistinfosource_rs)
target_compile_definitions(tst_artistinfosource_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_search_rs)
target_compile_definitions(tst_search_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_listeningstats_rs)
target_compile_definitions(tst_listeningstats_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_coverprovider_rs)
araeplay_add_ui_test(tst_playhistorymodel_rs)
araeplay_add_ui_test(tst_equalizerobject_rs)
target_compile_definitions(tst_equalizerobject_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_replaygainobject_rs)
target_compile_definitions(tst_replaygainobject_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
target_compile_definitions(tst_playhistorymodel_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_sortoptions_rs)
target_compile_definitions(tst_sortoptions_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_offlineerrortext: the texts of the offline cache from the Rust rules (S25).
araeplay_add_ui_test(tst_offlineerrortext_rs)

# The port of tst_offlinecontroller to the Rust objects OfflineController and OfflinePinsModel (crate araeplay_desktop, src/offline.rs), with their contracts.
araeplay_add_ui_test(tst_offlinecontroller_rs)
target_compile_definitions(tst_offlinecontroller_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_offlineglue: the stored settings, the covers, and the stored lyrics of the offline cache in the Rust program.
araeplay_add_ui_test(tst_offlineglue_rs)

# The port of tst_offlinemodeapp: the offline mode in the application (the state, the gate, the writes, the rules of the player).
araeplay_add_ui_test(tst_offlinemodeapp_rs)

# The port of tst_playbackoffline: the playback from the offline cache with the scripted player (the log of its URLs).
araeplay_add_ui_test(tst_playbackoffline_rs)

# The port of tst_appshortcuts to the Rust object AppShortcuts (crate araeplay_desktop, src/app_shortcuts.rs), and its contract.
araeplay_add_ui_test(tst_appshortcuts_rs)
target_compile_definitions(tst_appshortcuts_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_appsettings to the Rust object AppSettings (crate araeplay_desktop, src/app_settings.rs), and its contract.
araeplay_add_ui_test(tst_appsettings_rs)
target_compile_definitions(tst_appsettings_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The test of the Rust object PlaybackModes (crate araeplay_desktop, src/playback_modes.rs), with its contract.
araeplay_add_ui_test(tst_playbackmodes_rs)
target_compile_definitions(tst_playbackmodes_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The view of the play queue (crate araeplay_desktop, src/play_queue_model.rs). The feed of the tests is the test hook in testing.rs.
araeplay_add_ui_test(tst_playqueuemodel_rs)
target_compile_definitions(tst_playqueuemodel_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The view of the playback (crate araeplay_desktop, src/playback_controller.rs), with the omit list of its contract.
araeplay_add_ui_test(tst_playbackcontroller_rs)
target_compile_definitions(tst_playbackcontroller_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_playback to the Rust object Playback (crate araeplay_desktop, src/playback.rs), with its omit list of the contract.
araeplay_add_ui_test(tst_playback_rs)
araeplay_add_ui_test(tst_annotations_rs)
target_compile_definitions(tst_annotations_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_playlists_rs)
target_compile_definitions(tst_playlists_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_bookmarks_rs)
target_compile_definitions(tst_bookmarks_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_radiostations_rs)
target_compile_definitions(tst_radiostations_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_scrobbler_rs)
target_compile_definitions(tst_scrobbler_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_sleeptimer_rs)
araeplay_add_ui_test(tst_queueschedule_rs)
target_compile_definitions(tst_queueschedule_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
araeplay_add_ui_test(tst_queuesharing_rs)
target_compile_definitions(tst_queuesharing_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
target_compile_definitions(tst_sleeptimer_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
# The port of tst_discordcontroller to the Rust object DiscordController (crate araeplay_desktop, src/discord.rs), and its contract.
araeplay_add_ui_test(tst_discordcontroller_rs)
target_compile_definitions(tst_discordcontroller_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
# The port of tst_visualisercontroller to the Rust object VisualiserController (crate araeplay_desktop, src/visualiser.rs), and its contract.
araeplay_add_ui_test(tst_visualisercontroller_rs)
target_compile_definitions(tst_visualisercontroller_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
# The port of tst_visualisergeometry to the Rust rules of the triangles (crate araeplay_desktop, src/visualiser_geometry.rs).
araeplay_add_ui_test(tst_visualisergeometry_rs)
# The port of tst_visualiseritem to the Rust item VisualiserItem (crate araeplay_desktop, src/visualiser_item.rs), with its contract. The item is rendered with OpenGL.
araeplay_add_ui_test(tst_visualiseritem_rs)
target_compile_definitions(tst_visualiseritem_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
# The port of tst_visualisercost: a measurement of the CPU time of the visualiser with a real mpv player. It skips unless ARAEPLAY_COST is set.
araeplay_add_ui_test(tst_visualisercost_rs)
# The Rust lyrics object (S17). The window cases stop at the window steps (slice S29).
araeplay_add_ui_test(tst_lyricscontroller_rs)
target_compile_definitions(tst_lyricscontroller_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
# The Rust dynamic theme object (S17).
araeplay_add_ui_test(tst_dynamictheme_rs)
target_compile_definitions(tst_dynamictheme_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
target_compile_definitions(tst_playback_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# Renders every page of the application offscreen. With ARAEPLAY_SHOT_DIR set, the test also saves the images.
araeplay_add_ui_test(tst_uirender)

# Acts as a user does: key presses and clicks in the window, and the navigation between pages.
araeplay_add_ui_test(tst_uinavigation)

# The action "Play similar" in the menus of a song and of an artist, on the page of an artist, and in the menu of the bar.
araeplay_add_ui_test(tst_uisimilar)

# The page "History": the groups of a day, the sort control, play, clear, and the offline mode.
araeplay_add_ui_test(tst_uihistory)

# The Statistics page: periods, summary cards, daily bar chart, top lists, and navigation.
araeplay_add_ui_test(tst_uistats)

# The artist info on the page of an artist: the biography, the links, the similar artists, and the option that turns them on.
araeplay_add_ui_test(tst_uiartistinfo)

# The Home page: the rows of albums, the cache, and the offline mode.
araeplay_add_ui_test(tst_uihome)

# The sort control of the lists.
araeplay_add_ui_test(tst_uisort)

# The speed button and its popup.
araeplay_add_ui_test(tst_uispeed)

# The colours from the cover art of the song that plays.
araeplay_add_ui_test(tst_uidynamictheme)

# The links on the names of artists, albums, and songs.
araeplay_add_ui_test(tst_uilinks)

# Counts the requests for cover images while the layout changes.
araeplay_add_ui_test(tst_uicoverrequests)

# The settings window: the pages of the categories and their options.
araeplay_add_ui_test(tst_uisettings)

# Configurable in-app and global shortcuts.
araeplay_add_ui_test(tst_uishortcuts)

# The mini player: the window, its state, its controls, and its images.
araeplay_add_ui_test(tst_uiminiplayer)

# The group interface: the page, the dialogs, the bar, and the queue in a group. A second device runs in the same process.
araeplay_add_ui_test(tst_uigroup)

# The dialogs of Kirigami that the pages make: none of them makes a binding loop.
araeplay_add_ui_test(tst_uidialogs)

# The layout of every page at different window widths: no item reaches beyond the window.
araeplay_add_ui_test(tst_uilayout)

# The sidebar shows each entry once at every window width.
araeplay_add_ui_test(tst_uisidebar)

# The dividers between the columns: the sidebars, the side panel, and the pages. Resizing, the saved width, and the layout at the limits.
araeplay_add_ui_test(tst_uidividers)

# The side panel: resizing, the saved width, the tabs, and a guard against a width loop.
araeplay_add_ui_test(tst_uipanel)

# The module "Lyrics" of the side panel: the lookup, the display, the seek, and the follow of the position.
araeplay_add_ui_test(tst_uilyrics)

# The queue: the times, the clock times, the covers of the rows, and the cover of a song in a group.
araeplay_add_ui_test(tst_uiqueue)

# The playlists: owned and shared playlists, creating, renaming, deleting, reordering, and code import.
araeplay_add_ui_test(tst_uiplaylists)

# The mouse wheel moves the lists and the grids by the same distance as the system setting says.
araeplay_add_ui_test(tst_uiwheel)

# The start of an album and the change of a song: the timeline from the request to the first audio, and the stalls of the event loop.
araeplay_add_ui_test(tst_uistart)

# The offline interface: the menu items, the page action, the folder dialog, and the state icons.
araeplay_add_ui_test(tst_uioffline)

# The strip of the visualiser in the bar and its settings page.
araeplay_add_ui_test(tst_uivisualiser)

# The submenu, custom dialog, badge, tooltip, and group states of the sleep timer.
araeplay_add_ui_test(tst_uisleeptimer)

# The bookmarks page, dialog, playback mode menu item, and offline states.
araeplay_add_ui_test(tst_uibookmarks)

# The radio page, dialog, playback, and bar guards.
araeplay_add_ui_test(tst_uiradio)

# The helpers of the Rust UI objects (crate araeplay_desktop, module qt_support) with the real Qt: a list model that applies the changes of the core,
# the queue of one pending change, the enum names, and the maps of songs, albums, and artists. The probe objects have their own small QML module,
# registered as the application module is (QML_FOREIGN in a header).
add_library(araeplay_probeqml STATIC)
ecm_add_qml_module(araeplay_probeqml
    URI local.arae.araeplay.probe
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/local/arae/araeplay/probe
    GENERATE_PLUGIN_SOURCE)
target_sources(araeplay_probeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/probe/probetypes.h)
target_include_directories(araeplay_probeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/probe ${CMAKE_SOURCE_DIR}/src)
ecm_target_qml_sources(araeplay_probeqml SOURCES ${CMAKE_CURRENT_SOURCE_DIR}/probe/EnumProbe.qml)
target_link_libraries(araeplay_probeqml PUBLIC araeplay_desktop Qt6::Quick Qt6::Qml)

ecm_add_test(tst_rustprobe.cpp
    TEST_NAME tst_rustprobe
    LINK_LIBRARIES Qt6::Test Qt6::Quick araeplay_probeqml araeplay_probeqmlplugin)
target_include_directories(tst_rustprobe PRIVATE ${CMAKE_SOURCE_DIR}/src)
set_tests_properties(tst_rustprobe PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The port of the GroupText texts to the Rust object GroupText (crate araeplay_desktop, module group_text). The C++ class had no test.
araeplay_add_ui_test(tst_grouptext_rs)
target_compile_definitions(tst_grouptext_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The list model of the groups on the network (crate araeplay_desktop, module group_browser). The feed of the test is the hook in testing.rs.
araeplay_add_ui_test(tst_groupbrowser_rs)
target_compile_definitions(tst_groupbrowser_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_groupnotifier to the Rust object GroupNotifier (crate araeplay_desktop, module group_notifier). The events come from the hooks in testing.rs.
araeplay_add_ui_test(tst_groupnotifier_rs)
target_compile_definitions(tst_groupnotifier_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The three list models of a group (crate araeplay_desktop, modules group_members_model, group_queue_model, group_suggestions_model).
araeplay_add_ui_test(tst_groupmodels_rs)
target_compile_definitions(tst_groupmodels_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The Rust object GroupPlayback (crate araeplay_desktop, module group_playback): the properties, the signals, and the contract.
araeplay_add_ui_test(tst_groupplayback_rs)
target_compile_definitions(tst_groupplayback_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")

# The port of tst_groupglue to the Rust objects: the Rust device and a peer of the C++ group code (groupdevice.h).
araeplay_add_ui_test(tst_groupglue_rs)

# The ports of tst_mpris, tst_notifier, and tst_windowactivity to the Rust objects MprisLink, Notifier, and WindowActivity (S18).
araeplay_add_ui_test(tst_mpris_rs)
target_link_libraries(tst_mpris_rs PRIVATE Qt6::DBus)
araeplay_add_ui_test(tst_notifier_rs)
target_link_libraries(tst_notifier_rs PRIVATE Qt6::DBus)
araeplay_add_ui_test(tst_windowactivity_rs)

# The port of tst_trayicon to the Rust object TrayIcon and CloseToTray (S19).
araeplay_add_ui_test(tst_trayicon_rs)
target_compile_definitions(tst_trayicon_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
target_link_libraries(tst_trayicon_rs PRIVATE Qt6::DBus)

# The port of tst_globalshortcuts to the Rust object GlobalShortcuts (S20).
araeplay_add_ui_test(tst_globalshortcuts_rs)
target_compile_definitions(tst_globalshortcuts_rs PRIVATE ARAEPLAY_CONTRACT_DIR="${CMAKE_SOURCE_DIR}/src/ui/glue/autotests/contracts")
target_link_libraries(tst_globalshortcuts_rs PRIVATE Qt6::DBus)
