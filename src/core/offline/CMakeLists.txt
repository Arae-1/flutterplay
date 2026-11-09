# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(offline
    SOURCES
        offlinedownloader.cpp
        offlineerror.cpp
        offlinelocalfiles.cpp
        offlinemanager.cpp
        offlinemode.cpp
        offlinesettings.cpp
        offlinestorage.cpp
        offlinestore.cpp
        writequeue.cpp
        writequeuestore.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::library Araeplay::lyrics Qt6::Core Qt6::Network Qt6::Sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
