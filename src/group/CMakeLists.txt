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
        ${PROJECT_SOURCE_DIR}/src/ui/shim/groupmode.h
    PUBLIC_LIBS
        Araeplay::player
        Araeplay::queue
        Araeplay::testing
        Qt6::Core
        Qt6::Network
        Qt6::WebSockets
        KF6::DNSSD
    PRIVATE_LIBS PkgConfig::SODIUM araeplay_group_ffi)

add_executable(araeplay-synctest tools/synctest.cpp)
target_link_libraries(araeplay-synctest PRIVATE Araeplay::group Araeplay::player Araeplay::testing Qt6::Core)

if(BUILD_TESTING)
    # The tool streams from araeplay-fakeserver and uses its token function. It is a test tool.
    add_executable(araeplay-grouptest tools/grouptest.cpp)
    target_link_libraries(araeplay-grouptest PRIVATE Araeplay::group Araeplay::player Araeplay::api Qt6::Core)
    add_subdirectory(autotests)

    # The cross test: one role in Rust (the example grouptest of araeplay_group), the other role in C++ (araeplay-grouptest).
    # The two processes run on loopback with a local araeplay-fakeserver. The script compares the audio positions.
    find_package(Python3 COMPONENTS Interpreter)
    if(Python3_Interpreter_FOUND AND ARAEPLAY_RUST_GROUPTEST)
        foreach(direction IN ITEMS rust-host cpp-host)
            add_test(NAME group_crosstest_${direction}
                COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_CURRENT_SOURCE_DIR}/tools/crosstest.py ${direction}
                    --grouptest $<TARGET_FILE:araeplay-grouptest>
                    --fakeserver $<TARGET_FILE:araeplay-fakeserver>
                    --rust-grouptest ${ARAEPLAY_RUST_GROUPTEST}
                    --analyze ${CMAKE_CURRENT_SOURCE_DIR}/tools/groupsync_analyze.py)
            set_tests_properties(group_crosstest_${direction} PROPERTIES
                FIXTURES_REQUIRED rust_grouptest
                RUN_SERIAL TRUE
                TIMEOUT 120)
        endforeach()
    endif()
endif()
