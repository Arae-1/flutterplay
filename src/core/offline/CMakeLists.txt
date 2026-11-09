# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(offline
    SOURCES
        cachepolicy.cpp
        offlinesettings.cpp
        offlinestorage.cpp
        offlinestore.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::library Qt6::Core Qt6::Sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
