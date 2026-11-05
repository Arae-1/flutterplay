# SPDX-License-Identifier: GPL-3.0-or-later
cmake_minimum_required(VERSION 3.24)

project(araeplay VERSION 0.1.0 LANGUAGES CXX)

set(QT_MIN_VERSION "6.8.0")
set(KF_MIN_VERSION "6.10.0")

find_package(ECM ${KF_MIN_VERSION} REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH} ${CMAKE_CURRENT_SOURCE_DIR}/cmake)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)
include(ECMAddTests)
include(ECMQmlModule)
include(FeatureSummary)
include(CTest)
include(AraeplayModule)

option(ARAEPLAY_BUILD_GROUP "Build the group playing module (needs libsodium)" ON)

find_package(Qt6 ${QT_MIN_VERSION} REQUIRED COMPONENTS
    Core DBus Gui Network Qml Quick QuickControls2 Sql Test Widgets WebSockets)
find_package(KF6 ${KF_MIN_VERSION} REQUIRED COMPONENTS
    Config CoreAddons DNSSD GlobalAccel I18n IconThemes Notifications StatusNotifierItem)
find_package(KF6KirigamiAddons 1.8.0 REQUIRED)
find_package(Qt6Keychain 0.14.0 REQUIRED)

find_package(PkgConfig REQUIRED)
pkg_check_modules(MPV REQUIRED IMPORTED_TARGET mpv)
if(ARAEPLAY_BUILD_GROUP)
    pkg_check_modules(SODIUM REQUIRED IMPORTED_TARGET libsodium)
endif()

qt_policy(SET QTP0001 NEW)

add_subdirectory(src)
add_subdirectory(data)

feature_summary(WHAT ALL INCLUDE_QUIET_PACKAGES FATAL_ON_MISSING_REQUIRED_PACKAGES)
