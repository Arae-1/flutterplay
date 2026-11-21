# SPDX-License-Identifier: GPL-3.0-or-later
# Small C++ parts that the Rust UI objects need and that Rust cannot do. They hold no logic.
#  - texts.cpp: the translated texts (KLocalizedString) for the Rust objects.
#  - enums.h: the enum names that QML sees (header only; used by src/ui/qmltypes.h).
#  - backendparts.cpp: the make of the parts of Backend. The crate araeplay_desktop compiles it itself, because it needs the header that cxx-qt writes.
araeplay_add_module(shim
    SOURCES
        texts.cpp
    PUBLIC_LIBS
        Qt6::Core
        KF6::I18n)
