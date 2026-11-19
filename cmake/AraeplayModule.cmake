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

# Create the include directory of the automatic code generation of each target, at configure time.
# The compiler gets this directory as an include path. The object libraries that Qt makes for resources compile
# before the code generation makes the directory, and -Wmissing-include-dirs then gives a warning in a new build directory.
function(_araeplay_make_autogen_include_dirs directory)
    get_property(targets DIRECTORY ${directory} PROPERTY BUILDSYSTEM_TARGETS)
    foreach(target IN LISTS targets)
        get_target_property(binary_dir ${target} BINARY_DIR)
        get_target_property(automoc ${target} AUTOMOC)
        if(automoc)
            file(MAKE_DIRECTORY ${binary_dir}/${target}_autogen/include)
        endif()
    endforeach()
    get_property(subdirectories DIRECTORY ${directory} PROPERTY SUBDIRECTORIES)
    foreach(subdirectory IN LISTS subdirectories)
        _araeplay_make_autogen_include_dirs(${subdirectory})
    endforeach()
endfunction()
