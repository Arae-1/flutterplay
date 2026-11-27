# SPDX-License-Identifier: GPL-3.0-or-later
flutterplay_add_module(integration
    SOURCES
        actionids.cpp
        credentialstore.cpp
    PUBLIC_LIBS
        Qt6::Core
        Qt6Keychain::Qt6Keychain)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
