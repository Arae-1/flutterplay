# SPDX-License-Identifier: GPL-3.0-or-later
# C++ glue between the core libraries and the QML pages.
araeplay_add_module(uiglue
    SOURCES
        annotations.cpp
        appsettings.cpp
        closetotray.cpp
        coverartimageprovider.cpp
        equalizer.cpp
        kdetrayitem.cpp
        mpris.cpp
        mprisexporter.cpp
        playback.cpp
        replaygain.cpp
        scrobbler.cpp
        search.cpp
        session.cpp
        trayicon.cpp
        trayitem.cpp
    PUBLIC_LIBS
        Araeplay::api
        Araeplay::library
        Araeplay::integration
        Araeplay::queue
        Araeplay::player
        Araeplay::scrobble
        Qt6::Core
        Qt6::DBus
        Qt6::Network
        Qt6::Quick
        Qt6::Widgets
        KF6::ConfigCore
        KF6::I18n
        KF6::StatusNotifierItem)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
