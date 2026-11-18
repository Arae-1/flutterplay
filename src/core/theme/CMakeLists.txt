# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(theme
    SOURCES dynamiccolors.cpp hct.cpp kdecolorscheme.cpp
    PUBLIC_LIBS Qt6::Core Qt6::Gui)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
