# SPDX-License-Identifier: GPL-3.0-or-later
# Helpers for tests. flutterplay_testing is always available so core and group can link the moved helpers until S32 removes them.
add_library(flutterplay_testing STATIC
    mockhttpserver.cpp
    fakenavidrome.cpp
    subsonicauth.cpp
    clicktrack.cpp
    discoverybackend.cpp)
add_library(Flutterplay::testing ALIAS flutterplay_testing)
target_include_directories(flutterplay_testing PUBLIC ${PROJECT_SOURCE_DIR}/src)
target_link_libraries(flutterplay_testing PUBLIC Qt6::Core Qt6::Network)

# The fake server builds JSON objects with many text literals.
# They do not use the precompiled header, because the header uses this macro.
set_source_files_properties(fakenavidrome.cpp PROPERTIES COMPILE_OPTIONS "-UQT_NO_CAST_FROM_ASCII" SKIP_PRECOMPILE_HEADERS ON)

# The self-signed certificate and key are for tests only. They protect nothing.
qt_add_resources(flutterplay_testing flutterplay_testing_certificates
    PREFIX /flutterplay/testing
    FILES testcert.pem testkey.pem)

if(BUILD_TESTING)
    # A fake Navidrome server for manual runs of the application without a real server.
    add_executable(flutterplay-fakeserver fakeserver.cpp)
    set_source_files_properties(fakeserver.cpp PROPERTIES COMPILE_OPTIONS "-UQT_NO_CAST_FROM_ASCII" SKIP_PRECOMPILE_HEADERS ON)
    target_link_libraries(flutterplay-fakeserver PRIVATE Flutterplay::testing)

    add_subdirectory(autotests)
endif()
