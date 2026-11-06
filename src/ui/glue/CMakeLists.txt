# SPDX-License-Identifier: GPL-3.0-or-later
# C++ glue between the core libraries and the QML pages.
araeplay_add_module(uiglue
    SOURCES
        annotations.cpp
        appsettings.cpp
        coverartimageprovider.cpp
        equalizer.cpp
        mpris.cpp
        mprisexporter.cpp
        playback.cpp
        replaygain.cpp
        scrobbler.cpp
        search.cpp
        session.cpp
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
        KF6::ConfigCore
        KF6::I18n)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
