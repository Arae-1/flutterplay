# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(discord
    SOURCES
        discordclient.cpp
        discordprotocol.cpp
        presenceactivity.cpp
        presenceobserver.cpp
        presencetext.cpp
    PUBLIC_LIBS Araeplay::player Araeplay::queue Qt6::Core Qt6::Network)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
