# SPDX-License-Identifier: GPL-3.0-or-later
# The Rust crate araeplay_lyrics has the target name araeplay_lyrics, so this module has another target name.
araeplay_add_module(lyrics
    TARGET araeplay_lyrics_qt
    SOURCES lrcparser.cpp lrclibclient.cpp lyrics.cpp lyricsservice.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::library Qt6::Core Qt6::Network Qt6::Sql
    PRIVATE_LIBS araeplay_lyrics)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
