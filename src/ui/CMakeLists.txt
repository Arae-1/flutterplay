# SPDX-License-Identifier: GPL-3.0-or-later
add_subdirectory(glue)

add_executable(araeplay)

ecm_add_qml_module(araeplay
    URI local.arae.araeplay.app
    GENERATE_PLUGIN_SOURCE)

target_sources(araeplay PRIVATE main.cpp)

ecm_target_qml_sources(araeplay SOURCES
    qml/Main.qml
    qml/NowPlayingBar.qml
    qml/LibraryPage.qml)

target_compile_definitions(araeplay PRIVATE ARAEPLAY_VERSION="${PROJECT_VERSION}")

target_link_libraries(araeplay PRIVATE
    Araeplay::api
    Araeplay::library
    Araeplay::queue
    Araeplay::player
    Araeplay::offline
    Araeplay::scrobble
    Araeplay::lyrics
    Araeplay::integration
    Araeplay::uiglue
    Qt6::Quick
    Qt6::Qml
    Qt6::Gui
    Qt6::QuickControls2
    Qt6::Widgets
    KF6::CoreAddons
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)

if(TARGET araeplay_group)
    target_link_libraries(araeplay PRIVATE Araeplay::group)
endif()

install(TARGETS araeplay ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})
