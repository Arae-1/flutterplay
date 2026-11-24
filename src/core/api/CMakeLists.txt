# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(api
    SOURCES
        htmltext.cpp
        httptransport.cpp
        nativeclient.cpp
        nativeparser.cpp
        artistinfo.h
        records.h
        redaction.cpp
        serverprofile.cpp
        subsonicclient.cpp
        subsonicparser.cpp
    PUBLIC_LIBS Araeplay::testing Qt6::Core Qt6::Network)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
