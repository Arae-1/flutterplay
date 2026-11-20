# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(group
    SOURCES
        aeadchannel.cpp
        clock.cpp
        clocksync.cpp
        controllersyncplayer.cpp
        cpace.cpp
        cpacesession.cpp
        delayedchannel.cpp
        delaymodel.cpp
        discoverybackend.cpp
        discoveryrecord.cpp
        driftcontroller.cpp
        groupadvertiser.cpp
        groupbrowser.cpp
        groupguesttransport.cpp
        grouplog.cpp
        groupmodels.cpp
        groupplayback.cpp
        grouphosttransport.cpp
        groupsessionhost.cpp
        groupsessionmember.cpp
        groupwire.cpp
        joinkey.cpp
        kdnssdbackend.cpp
        mpvsyncplayer.cpp
        peerwatchdog.cpp
        sessionstate.cpp
        sessiontransportlink.cpp
        sessionwire.cpp
        simulatedlink.cpp
        syncguest.cpp
        synclog.cpp
        synchost.cpp
        syncplayer.cpp
        synctransportlink.cpp
    PUBLIC_LIBS
        Araeplay::player
        Araeplay::queue
        Qt6::Core
        Qt6::Network
        Qt6::WebSockets
        KF6::DNSSD
    PRIVATE_LIBS PkgConfig::SODIUM araeplay_group_ffi)

add_executable(araeplay-synctest tools/synctest.cpp)
target_link_libraries(araeplay-synctest PRIVATE Araeplay::group Araeplay::player Qt6::Core)

if(BUILD_TESTING)
    # The tool streams from araeplay-fakeserver and uses its token function. It is a test tool.
    add_executable(araeplay-grouptest tools/grouptest.cpp)
    target_link_libraries(araeplay-grouptest PRIVATE Araeplay::group Araeplay::player Araeplay::api Qt6::Core)
    add_subdirectory(autotests)
endif()
