# SPDX-License-Identifier: GPL-3.0-or-later
# Define one module library.
#
#   araeplay_add_module(<name>
#       SOURCES <file>...
#       PUBLIC_LIBS <target>...
#       PRIVATE_LIBS <target>...)
#
# The target is araeplay_<name>. The alias is Araeplay::<name>.
# All headers are included relative to the src directory, for example "core/api/serverprofile.h".
function(araeplay_add_module name)
    cmake_parse_arguments(ARG "" "" "SOURCES;PUBLIC_LIBS;PRIVATE_LIBS" ${ARGN})
    add_library(araeplay_${name} STATIC ${ARG_SOURCES})
    add_library(Araeplay::${name} ALIAS araeplay_${name})
    target_include_directories(araeplay_${name} PUBLIC ${PROJECT_SOURCE_DIR}/src)
    target_link_libraries(araeplay_${name}
        PUBLIC ${ARG_PUBLIC_LIBS}
        PRIVATE ${ARG_PRIVATE_LIBS})
endfunction()

# Define one Qt Test executable and register it with CTest.
#
#   araeplay_add_test(<name> SOURCE <file> LIBS <target>...)
function(araeplay_add_test name)
    cmake_parse_arguments(ARG "" "SOURCE" "LIBS" ${ARGN})
    ecm_add_test(${ARG_SOURCE}
        TEST_NAME ${name}
        LINK_LIBRARIES Qt6::Test ${ARG_LIBS})
endfunction()
