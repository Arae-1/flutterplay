# SPDX-License-Identifier: GPL-3.0-or-later
cmake_minimum_required(VERSION 3.24)

project(araeplay VERSION 0.1.0 LANGUAGES CXX)

# Which classes the QML types use: the C++ classes ("cpp") or the Rust classes ("rust"). See src/ui/qmltypes.h and BUILDING.md.
set(ARAEPLAY_UI_BACKEND "rust" CACHE STRING "The classes behind the QML types: cpp or rust")
set_property(CACHE ARAEPLAY_UI_BACKEND PROPERTY STRINGS cpp rust)
if(NOT ARAEPLAY_UI_BACKEND MATCHES "^(cpp|rust)$")
    message(FATAL_ERROR "ARAEPLAY_UI_BACKEND is \"${ARAEPLAY_UI_BACKEND}\". Use cpp or rust.")
endif()

option(ARAEPLAY_BENCH "Include the benchmark QML hook for scripted runs" OFF)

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
include(AraeplayBuildSpeed)

find_package(Qt6 ${QT_MIN_VERSION} REQUIRED COMPONENTS
    Core DBus Gui Network Qml Quick QuickControls2 Sql Widgets WebSockets)
if(BUILD_TESTING)
    find_package(Qt6 ${QT_MIN_VERSION} REQUIRED COMPONENTS Test)
endif()
find_package(KF6 ${KF_MIN_VERSION} REQUIRED COMPONENTS
    Config CoreAddons DNSSD GlobalAccel I18n IconThemes Notifications StatusNotifierItem)
find_package(KF6KirigamiAddons 1.8.0 REQUIRED)
find_package(Qt6Keychain 0.14.0 REQUIRED)

find_package(PkgConfig REQUIRED)
pkg_check_modules(MPV REQUIRED IMPORTED_TARGET mpv)
pkg_check_modules(SODIUM REQUIRED IMPORTED_TARGET libsodium>=1.0.19)

qt_policy(SET QTP0001 NEW)

if(ARAEPLAY_PRECOMPILED_HEADERS)
    araeplay_setup_pch()
endif()

add_subdirectory(rust)
add_subdirectory(src)
add_subdirectory(data)

if(ARAEPLAY_PRECOMPILED_HEADERS)
    cmake_language(DEFER DIRECTORY ${CMAKE_SOURCE_DIR} CALL araeplay_reuse_pch ${CMAKE_SOURCE_DIR})
endif()
cmake_language(DEFER DIRECTORY ${CMAKE_SOURCE_DIR} CALL _araeplay_make_autogen_include_dirs ${CMAKE_SOURCE_DIR})

feature_summary(WHAT ALL INCLUDE_QUIET_PACKAGES FATAL_ON_MISSING_REQUIRED_PACKAGES)
