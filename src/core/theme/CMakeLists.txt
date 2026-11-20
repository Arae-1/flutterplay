# SPDX-License-Identifier: GPL-3.0-or-later
# The Rust crate araeplay_theme has the target name araeplay_theme, so this module has another target name.
araeplay_add_module(theme
    TARGET araeplay_theme_qt
    SOURCES dynamiccolors.cpp hct.cpp kdecolorscheme.cpp
    PUBLIC_LIBS Qt6::Core Qt6::Gui
    PRIVATE_LIBS araeplay_theme)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
