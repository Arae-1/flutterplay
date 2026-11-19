# SPDX-License-Identifier: GPL-3.0-or-later
# Options that make the build of a developer faster. They are active only when the tests are built (BUILD_TESTING is on).
# The build of a package (BUILD_TESTING off) does not use them.
#
#   - Precompiled header for the common Qt headers (option ARAEPLAY_PRECOMPILED_HEADERS).

include(CMakeDependentOption)

cmake_dependent_option(ARAEPLAY_PRECOMPILED_HEADERS "Use a precompiled header for the common Qt headers" ON "BUILD_TESTING" OFF)

# One donor target holds the precompiled header. All other targets reuse it.
# GCC accepts a precompiled header from a target with other macro definitions and include directories.
# It rejects the header for a macro that the header uses and that the target defines in another way.
# The macro QT_FORCE_ASSERTS changes the Qt headers, so the tests of ECM need their own donor.
function(_araeplay_add_pch_donor name)
    file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/${name}.cpp "")
    add_library(${name} OBJECT ${CMAKE_CURRENT_BINARY_DIR}/${name}.cpp)
    set_target_properties(${name} PROPERTIES AUTOMOC OFF)
    target_link_libraries(${name} PRIVATE Qt6::Core)
    target_compile_definitions(${name} PRIVATE ${ARGN})
    target_precompile_headers(${name} PRIVATE ${PROJECT_SOURCE_DIR}/cmake/pch/araeplay_pch.h)
endfunction()

# Make the donor targets. Call this function before the targets that use the header.
function(araeplay_setup_pch)
    _araeplay_add_pch_donor(araeplay_pch)
    _araeplay_add_pch_donor(araeplay_pch_asserts QT_FORCE_ASSERTS)
endfunction()

# Let the targets of a directory and of its subdirectories reuse a donor. Call this function after all targets exist.
function(araeplay_reuse_pch directory)
    get_property(targets DIRECTORY ${directory} PROPERTY BUILDSYSTEM_TARGETS)
    foreach(target IN LISTS targets)
        get_target_property(type ${target} TYPE)
        get_target_property(libraries ${target} LINK_LIBRARIES)
        get_target_property(definitions ${target} COMPILE_DEFINITIONS)
        # The flags of mpv have -pthread. This defines _REENTRANT, and the compiler rejects the header.
        if(NOT type MATCHES "^(EXECUTABLE|STATIC_LIBRARY)$" OR target MATCHES "^araeplay_pch" OR "PkgConfig::MPV" IN_LIST libraries)
            continue()
        endif()
        if("QT_FORCE_ASSERTS" IN_LIST definitions)
            target_precompile_headers(${target} REUSE_FROM araeplay_pch_asserts)
        else()
            target_precompile_headers(${target} REUSE_FROM araeplay_pch)
        endif()
    endforeach()
    get_property(subdirectories DIRECTORY ${directory} PROPERTY SUBDIRECTORIES)
    foreach(subdirectory IN LISTS subdirectories)
        araeplay_reuse_pch(${subdirectory})
    endforeach()
endfunction()
