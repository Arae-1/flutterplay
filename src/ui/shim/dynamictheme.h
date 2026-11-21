// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The Qt parts of the Rust object DynamicTheme (QML name DynamicTheme). The rules are in araeplay_desktop_logic::dynamic_theme. The
// functions are in dynamictheme.cpp, which the crate araeplay_desktop compiles, because they use the headers that cxx-qt writes.
//
// The colour scheme file and the palette come from the C++ class KdeColorScheme (src/core/theme). That code moves to Rust with the
// removal of src/core (slice S32).

#include "rust/cxx.h"

#include <QString>

#include <cstdint>

namespace Araeplay::Shim
{
class SchemeWriter;

/// The source colour of a cover: the file when it is set, else the image data. -1 when the image has no clear colour.
int64_t coverSourceColour(const QString &file, ::rust::Slice<const uint8_t> data);
/// True when the system uses the dark colour scheme.
bool systemColourSchemeIsDark();

/// The writer of the colour scheme of the application: the scheme file, the property KDE_COLOR_SCHEME_PATH, and the palette. The
/// writer gives the system colours back when it is deleted.
SchemeWriter *newSchemeWriter();
void deleteSchemeWriter(SchemeWriter *writer);
/// Apply the scheme of a source colour (light or dark, as the argument says).
void applyScheme(SchemeWriter *writer, uint32_t source, bool dark);
/// Give the system colours back.
void restoreScheme(SchemeWriter *writer);
} // namespace Araeplay::Shim
