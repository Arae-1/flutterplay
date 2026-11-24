# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(queue
    SOURCES
        playbackmodes.cpp
        playqueuemodel.cpp
        playqueuesync.cpp
        queuecode.cpp
        shuffle.cpp
    PUBLIC_LIBS Araeplay::api Araeplay::shim Qt6::Core)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
