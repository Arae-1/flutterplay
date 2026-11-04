# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(integration
    SOURCES
        actionids.cpp
        credentialstore.cpp
    PUBLIC_LIBS
        Araeplay::player
        Araeplay::queue
        Qt6::Core
        Qt6::DBus
        KF6::GlobalAccel
        KF6::Notifications
        KF6::StatusNotifierItem
        Qt6Keychain::Qt6Keychain)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
