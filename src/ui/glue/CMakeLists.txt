# SPDX-License-Identifier: GPL-3.0-or-later
# C++ glue between the core libraries and the QML pages.
araeplay_add_module(uiglue
    SOURCES
        appsettings.cpp
        coverartimageprovider.cpp
        equalizer.cpp
        playback.cpp
        replaygain.cpp
        search.cpp
        session.cpp
    PUBLIC_LIBS
        Araeplay::api
        Araeplay::library
        Araeplay::integration
        Araeplay::queue
        Araeplay::player
        Qt6::Core
        Qt6::Network
        Qt6::Quick
        KF6::ConfigCore
        KF6::I18n)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
