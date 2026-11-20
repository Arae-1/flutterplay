# SPDX-License-Identifier: GPL-3.0-or-later
# The test-only QML module of the spike of slice S1. It has its own foreign header and its own QML file.
add_library(araeplay_spikeqml STATIC)
ecm_add_qml_module(araeplay_spikeqml
    URI local.arae.araeplay.spike
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/local/arae/araeplay/spike
    GENERATE_PLUGIN_SOURCE)
target_sources(araeplay_spikeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/spiketypes.h)
target_include_directories(araeplay_spikeqml PRIVATE ${CMAKE_CURRENT_SOURCE_DIR})
ecm_target_qml_sources(araeplay_spikeqml SOURCES ${CMAKE_CURRENT_SOURCE_DIR}/SpikeProbe.qml)
target_link_libraries(araeplay_spikeqml PUBLIC araeplay_desktop Qt6::Quick Qt6::Qml)

add_executable(tst_s1spike tst_s1spike.cpp)
target_link_libraries(tst_s1spike PRIVATE araeplay_spikeqml araeplay_spikeqmlplugin Qt6::Test Qt6::Quick)
add_test(NAME tst_s1spike COMMAND tst_s1spike)
set_tests_properties(tst_s1spike PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
