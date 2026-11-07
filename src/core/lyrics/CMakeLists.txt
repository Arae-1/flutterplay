# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(lyrics
    SOURCES lrcparser.cpp lrclibclient.cpp lyrics.cpp lyricsservice.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::library Qt6::Core Qt6::Network Qt6::Sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
