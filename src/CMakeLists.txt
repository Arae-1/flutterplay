# SPDX-License-Identifier: GPL-3.0-or-later
add_subdirectory(core)
add_subdirectory(integration)
if(ARAEPLAY_BUILD_GROUP)
    add_subdirectory(group)
endif()
add_subdirectory(ui)
