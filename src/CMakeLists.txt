# SPDX-License-Identifier: GPL-3.0-or-later
if(BUILD_TESTING)
    add_subdirectory(testing)
endif()
add_subdirectory(core)
add_subdirectory(integration)
add_subdirectory(group)
add_subdirectory(ui)
