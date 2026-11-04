# SPDX-License-Identifier: GPL-3.0-or-later
# Helpers for tests. This directory is built only when BUILD_TESTING is on.
add_library(araeplay_testing STATIC mockhttpserver.cpp)
add_library(Araeplay::testing ALIAS araeplay_testing)
target_include_directories(araeplay_testing PUBLIC ${PROJECT_SOURCE_DIR}/src)
target_link_libraries(araeplay_testing PUBLIC Qt6::Core Qt6::Network)

# The self-signed certificate and key are for tests only. They protect nothing.
qt_add_resources(araeplay_testing araeplay_testing_certificates
    PREFIX /araeplay/testing
    FILES testcert.pem testkey.pem)
