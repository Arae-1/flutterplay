# SPDX-License-Identifier: GPL-3.0-or-later
# A small project that builds only the generator of the golden file. It compiles the wire sources of
# src/group (and what they need), so it does not build the app, mpv, or the Rust crates.
#   cmake -S rust/crates/araeplay-group-wire/golden -B build-golden -G Ninja -DCMAKE_BUILD_TYPE=Debug
#   nice -n 10 ninja -C build-golden gen_golden
cmake_minimum_required(VERSION 3.25)
project(araeplay_group_wire_golden LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Network WebSockets)
find_package(PkgConfig REQUIRED)
pkg_check_modules(SODIUM REQUIRED IMPORTED_TARGET libsodium)

# The sources must be those of commit 1c40c19 (the C++ wire code before the Rust port). See gen_golden.cpp.
# src/group, from the directory of this file (rust/crates/araeplay-group-wire/golden).
cmake_path(ABSOLUTE_PATH CMAKE_CURRENT_LIST_DIR NORMALIZE OUTPUT_VARIABLE golden_dir)
cmake_path(APPEND golden_dir "../../../../src" OUTPUT_VARIABLE src_dir)
cmake_path(NORMAL_PATH src_dir)

add_executable(gen_golden
    gen_golden.cpp
    ${src_dir}/group/discoveryrecord.cpp
    ${src_dir}/group/groupwire.cpp
    ${src_dir}/group/grouplog.cpp
    ${src_dir}/group/sessionstate.cpp
    ${src_dir}/group/sessionwire.cpp
    ${src_dir}/group/synctransportlink.cpp
    # The link classes in synctransportlink.cpp need the sync objects and the transports to link.
    ${src_dir}/group/aeadchannel.cpp
    ${src_dir}/group/clock.cpp
    ${src_dir}/group/clocksync.cpp
    ${src_dir}/group/cpace.cpp
    ${src_dir}/group/cpacesession.cpp
    ${src_dir}/group/driftcontroller.cpp
    ${src_dir}/group/groupguesttransport.cpp
    ${src_dir}/group/grouphosttransport.cpp
    ${src_dir}/group/joinkey.cpp
    ${src_dir}/group/peerwatchdog.cpp
    ${src_dir}/group/syncguest.cpp
    ${src_dir}/group/synchost.cpp
    ${src_dir}/group/synclog.cpp
    ${src_dir}/group/syncplayer.cpp)
target_include_directories(gen_golden PRIVATE ${src_dir})
target_link_libraries(gen_golden PRIVATE Qt6::Core Qt6::Network Qt6::WebSockets PkgConfig::SODIUM)
