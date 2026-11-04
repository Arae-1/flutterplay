# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(library
    SOURCES song.cpp
    PUBLIC_LIBS Araeplay::api Qt6::Core Qt6::Sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
