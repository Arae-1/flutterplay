# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(queue
    SOURCES
        playqueuemodel.cpp
        playqueuesync.cpp
    PUBLIC_LIBS Araeplay::api Qt6::Core)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
