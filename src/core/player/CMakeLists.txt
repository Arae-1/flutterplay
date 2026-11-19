# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(player
    SOURCES
        audioanalysis.cpp
        barlevels.cpp
        clicktrack.cpp
        equalizer.cpp
        logredaction.cpp
        playbackcontroller.cpp
        replaygain.cpp
        mpvplayer.cpp
        playbackstate.cpp
        streaminfo.h
        waveformhistory.cpp
    PUBLIC_LIBS Araeplay::queue Qt6::Core
    PRIVATE_LIBS PkgConfig::MPV)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
