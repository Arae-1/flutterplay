# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(player
    SOURCES
        clicktrack.cpp
        mpvplayer.cpp
        playbackstate.cpp
    PUBLIC_LIBS Qt6::Core
    PRIVATE_LIBS PkgConfig::MPV)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
