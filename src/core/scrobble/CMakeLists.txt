# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(scrobble
    SOURCES
        playtracker.cpp
        scrobblequeue.cpp
        scrobblerule.cpp
        scrobblestore.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::library Qt6::Core Qt6::Sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
