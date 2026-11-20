# SPDX-License-Identifier: GPL-3.0-or-later
# Standalone build of the golden vector generator. It compiles only the four crypto files of src/group.
# It is not a part of the main build. See the header of gen_golden.cpp for the commands.
cmake_minimum_required(VERSION 3.21)
project(araeplay_group_crypto_golden LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(Qt6 REQUIRED COMPONENTS Core)
find_package(PkgConfig REQUIRED)
pkg_check_modules(SODIUM REQUIRED IMPORTED_TARGET libsodium>=1.0.19)

# The root of the repository is four levels above this file.
get_filename_component(ARAEPLAY_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../../.." ABSOLUTE)
set(GROUP_DIR ${ARAEPLAY_ROOT}/src/group)

add_executable(gen_golden
    gen_golden.cpp
    ${GROUP_DIR}/aeadchannel.cpp
    ${GROUP_DIR}/cpace.cpp
    ${GROUP_DIR}/cpacesession.cpp
    ${GROUP_DIR}/joinkey.cpp)
target_include_directories(gen_golden PRIVATE ${ARAEPLAY_ROOT}/src)
target_link_libraries(gen_golden PRIVATE Qt6::Core PkgConfig::SODIUM)
