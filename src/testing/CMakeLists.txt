# SPDX-License-Identifier: GPL-3.0-or-later
# Helpers for tests. This directory is built only when BUILD_TESTING is on.
add_library(araeplay_testing STATIC mockhttpserver.cpp fakenavidrome.cpp)
add_library(Araeplay::testing ALIAS araeplay_testing)
target_include_directories(araeplay_testing PUBLIC ${PROJECT_SOURCE_DIR}/src)
target_link_libraries(araeplay_testing PUBLIC Araeplay::api Qt6::Core Qt6::Network)

# The fake server builds JSON objects with many text literals.
# They do not use the precompiled header, because the header uses this macro.
set_source_files_properties(fakenavidrome.cpp fakeserver.cpp PROPERTIES COMPILE_OPTIONS "-UQT_NO_CAST_FROM_ASCII" SKIP_PRECOMPILE_HEADERS ON)

# The self-signed certificate and key are for tests only. They protect nothing.
qt_add_resources(araeplay_testing araeplay_testing_certificates
    PREFIX /araeplay/testing
    FILES testcert.pem testkey.pem)

# A fake Navidrome server for manual runs of the application without a real server.
add_executable(araeplay-fakeserver fakeserver.cpp)
target_link_libraries(araeplay-fakeserver PRIVATE Araeplay::testing Araeplay::player)

add_subdirectory(autotests)
