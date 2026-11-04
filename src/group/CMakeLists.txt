# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(group
    SOURCES joinkey.cpp
    PUBLIC_LIBS
        Araeplay::player
        Araeplay::queue
        Qt6::Core
        Qt6::Network
        Qt6::WebSockets
        KF6::DNSSD
    PRIVATE_LIBS PkgConfig::SODIUM)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
