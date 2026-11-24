# SPDX-License-Identifier: GPL-3.0-or-later
add_subdirectory(shim)
add_subdirectory(glue)

# The QML module of the application. One static library holds the module. The executable and all tests of the UI link this library,
# so the QML files are compiled one time.
add_library(araeplay_appqml STATIC)
ecm_add_qml_module(araeplay_appqml
    URI local.arae.araeplay.app
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/local/arae/araeplay/app
    GENERATE_PLUGIN_SOURCE)
add_library(Araeplay::appqml ALIAS araeplay_appqml)

set(dir ${CMAKE_CURRENT_SOURCE_DIR})
# shim/enums.h has Q_OBJECT classes (the enum names of the Rust objects). moc runs on it as part of this target.
# shim/closetotray.{h,cpp} is the close guard event filter that uses the Rust types AppSettings and TrayIcon.
target_sources(araeplay_appqml PRIVATE
    ${dir}/qmltypes.h
    ${dir}/shim/enums.h
    ${dir}/shim/closetotray.h
    ${dir}/shim/closetotray.cpp)
target_include_directories(araeplay_appqml PRIVATE ${dir})

set_source_files_properties(${dir}/qml/Hearts.qml ${dir}/qml/ScrollPositions.qml ${dir}/qml/Navigation.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)

ecm_target_qml_sources(araeplay_appqml SOURCES
    ${dir}/qml/Main.qml
    ${dir}/qml/MiniPlayerWindow.qml
    ${dir}/qml/Hearts.qml
    ${dir}/qml/ModeMenuItem.qml
    ${dir}/qml/ModeToggle.qml
    ${dir}/qml/PlaybackModeButton.qml
    ${dir}/qml/NowPlayingBar.qml
    ${dir}/qml/TransportButtons.qml
    ${dir}/qml/CurrentFavoriteButton.qml
    ${dir}/qml/EqualizerModule.qml
    ${dir}/qml/FavoriteButton.qml
    ${dir}/qml/HeartIcon.qml
    ${dir}/qml/ScrollingText.qml
    ${dir}/qml/ScrollMemory.qml
    ${dir}/qml/WheelScroll.qml
    ${dir}/qml/ScrollPositions.qml
    ${dir}/qml/Navigation.qml
    ${dir}/qml/NameLink.qml
    ${dir}/qml/NameLine.qml
    ${dir}/qml/FavoriteMenuItem.qml
    ${dir}/qml/PlaybackSettingsPage.qml
    ${dir}/qml/StarRating.qml
    ${dir}/qml/NowPlayingModule.qml
    ${dir}/qml/PanelModule.qml
    ${dir}/qml/QueueList.qml
    ${dir}/qml/QueueModule.qml
    ${dir}/qml/QueueImportDialog.qml
    ${dir}/qml/SearchBox.qml
    ${dir}/qml/SeekBar.qml
    ${dir}/qml/SidePanel.qml
    ${dir}/qml/ResizeHandle.qml
    ${dir}/qml/PageColumnHandle.qml
    ${dir}/qml/ResizableSidebar.qml
    ${dir}/qml/SongDelegate.qml
    ${dir}/qml/SongMenu.qml
    ${dir}/qml/AddToPlaylistMenu.qml
    ${dir}/qml/NewPlaylistDialog.qml
    ${dir}/qml/AlbumGrid.qml
    ${dir}/qml/AlbumMenu.qml
    ${dir}/qml/AlbumRow.qml
    ${dir}/qml/AlbumTile.qml
    ${dir}/qml/HistoryList.qml
    ${dir}/qml/HistoryPage.qml
    ${dir}/qml/StatsPage.qml
    ${dir}/qml/HomePage.qml
    ${dir}/qml/AudioSettingsPage.qml
    ${dir}/qml/GeneralSettingsPage.qml
    ${dir}/qml/LibrarySettingsPage.qml
    ${dir}/qml/ServerSettingsPage.qml
    ${dir}/qml/SettingsPage.qml
    ${dir}/qml/SettingsWindow.qml
    ${dir}/qml/ShortcutCaptureButton.qml
    ${dir}/qml/ShortcutsSettingsPage.qml
    ${dir}/qml/AlbumsPage.qml
    ${dir}/qml/ArtistHeader.qml
    ${dir}/qml/ArtistInfoSection.qml
    ${dir}/qml/ArtistTile.qml
    ${dir}/qml/ArtistImage.qml
    ${dir}/qml/ArtistList.qml
    ${dir}/qml/ArtistsPage.qml
    ${dir}/qml/BookmarkDialog.qml
    ${dir}/qml/BookmarksPage.qml
    ${dir}/qml/CoverArt.qml
    ${dir}/qml/FavoritesPage.qml
    ${dir}/qml/GenreList.qml
    ${dir}/qml/GenresPage.qml
    ${dir}/qml/GroupModule.qml
    ${dir}/qml/GroupOverview.qml
    ${dir}/qml/DiscordSettingsPage.qml
    ${dir}/qml/DiscordTemplateField.qml
    ${dir}/qml/DiscordPreviewCard.qml
    ${dir}/qml/GroupPage.qml
    ${dir}/qml/HostGroupDialog.qml
    ${dir}/qml/JoinGroupDialog.qml
    ${dir}/qml/LatencyOffsetControl.qml
    ${dir}/qml/LeaveGroupButton.qml
    ${dir}/qml/LyricsModule.qml
    ${dir}/qml/OfflineAction.qml
    ${dir}/qml/OfflineBadge.qml
    ${dir}/qml/OfflineBar.qml
    ${dir}/qml/OfflineButton.qml
    ${dir}/qml/OfflineFolderDialog.qml
    ${dir}/qml/OfflineSettingsPage.qml
    ${dir}/qml/OfflineMenuItem.qml
    ${dir}/qml/OfflinePopup.qml
    ${dir}/qml/OfflineStateIcon.qml
    ${dir}/qml/PlayAction.qml
    ${dir}/qml/PlayMenu.qml
    ${dir}/qml/PlaySimilarMenuItem.qml
    ${dir}/qml/PlaylistList.qml
    ${dir}/qml/RefreshAction.qml
    ${dir}/qml/PlaylistsPage.qml
    ${dir}/qml/RadioPage.qml
    ${dir}/qml/RadioStationDialog.qml
    ${dir}/qml/SearchPage.qml
    ${dir}/qml/SetupPage.qml
    ${dir}/qml/SongList.qml
    ${dir}/qml/SongsPage.qml
    ${dir}/qml/SleepTimerDialog.qml
    ${dir}/qml/SleepTimerMenu.qml
    ${dir}/qml/SortBar.qml
    ${dir}/qml/SortControl.qml
    ${dir}/qml/SortState.qml
    ${dir}/qml/SpeedButton.qml
    ${dir}/qml/SyncStatusBar.qml
    ${dir}/qml/ColourButton.qml
    ${dir}/qml/VisualiserSettingsPage.qml
    ${dir}/qml/VisualiserStrip.qml)

if(ARAEPLAY_BENCH)
    ecm_target_qml_sources(araeplay_appqml SOURCES ${dir}/qml/BenchHook.qml)
endif()

# qmltypes.h reads ARAEPLAY_UI_RUST. The tests that include the header link this target, so they get the same value.
if(ARAEPLAY_UI_BACKEND STREQUAL "rust")
    target_compile_definitions(araeplay_appqml PUBLIC ARAEPLAY_UI_RUST=1)
else()
    target_compile_definitions(araeplay_appqml PUBLIC ARAEPLAY_UI_RUST=0)
endif()

# The model of the history page is a Rust object (crate araeplay_desktop). qmltypes.h registers it in this module.
target_link_libraries(araeplay_appqml PUBLIC
    araeplay_desktop
    Araeplay::uiglue
    Qt6::Quick
    Qt6::Qml
    Qt6::QuickControls2)

# Link the module with its plugin target. The plugin target makes the static registration of the module part of the program.
function(araeplay_link_app_qml target)
    target_link_libraries(${target} PRIVATE Araeplay::appqml araeplay_appqmlplugin)
endfunction()

add_executable(araeplay)
araeplay_link_app_qml(araeplay)

target_sources(araeplay PRIVATE main.cpp)

target_compile_definitions(araeplay PRIVATE ARAEPLAY_VERSION="${PROJECT_VERSION}")
if(ARAEPLAY_BENCH)
    target_compile_definitions(araeplay PRIVATE ARAEPLAY_BENCH=1)
endif()

target_link_libraries(araeplay PRIVATE
    Araeplay::api
    Araeplay::library
    Araeplay::queue
    Araeplay::player
    Araeplay::offline
    Araeplay::scrobble
    Araeplay::lyrics
    Araeplay::integration
    Qt6::Gui
    Qt6::Widgets
    KF6::CoreAddons
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)

if(TARGET araeplay_group)
    target_link_libraries(araeplay PRIVATE Araeplay::group)
endif()

install(TARGETS araeplay ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})

if(BUILD_TESTING)
    add_subdirectory(autotests)

    # Smoke test: the application loads its QML offscreen and keeps running. A QML error ends it with exit code 255.
    # The test runs it for 5 s. Exit code 124 (stopped by the time limit) means success.
    add_test(NAME araeplay_loads_offscreen
        COMMAND sh -c "timeout 5 $<TARGET_FILE:araeplay>; test $? -eq 124")
    set_tests_properties(araeplay_loads_offscreen PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;XDG_DATA_HOME=${CMAKE_CURRENT_BINARY_DIR}/smoke/data;XDG_CACHE_HOME=${CMAKE_CURRENT_BINARY_DIR}/smoke/cache;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
endif()
