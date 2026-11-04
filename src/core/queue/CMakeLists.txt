# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(queue
    SOURCES playqueue.cpp
    PUBLIC_LIBS Qt6::Core)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
