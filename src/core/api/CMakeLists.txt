# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(api
    SOURCES
        httptransport.cpp
        nativeclient.cpp
        nativeparser.cpp
        records.h
        redaction.cpp
        serverprofile.cpp
        subsonicauth.cpp
        subsonicclient.cpp
        subsonicparser.cpp
    PUBLIC_LIBS Qt6::Core Qt6::Network)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
