// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The Qt parts of the Rust object DynamicTheme (QML name DynamicTheme). The rules are in flutterplay_desktop_logic::dynamic_theme and
// the colour scheme calculation/formatting is in flutterplay_theme. The functions are in dynamictheme.cpp, which the crate
// flutterplay_desktop compiles.

#include "rust/cxx.h"

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
class SchemeWriter;

/// Decode a cover image (from @p file when non-empty, else @p data), scale down to at most @p maxSide, and return RGBA8888 bytes
/// with @p width and @p height set. Empty when the image cannot be read.
::rust::Vec<uint8_t> decodeCoverSample(const QString &file, ::rust::Slice<const uint8_t> data, uint32_t maxSide, uint32_t &width, uint32_t &height);
/// True when the system uses the dark colour scheme.
bool systemColourSchemeIsDark();

/// The writer of the colour scheme of the application: the scheme file, the property KDE_COLOR_SCHEME_PATH, and the palette. The
/// writer gives the system colours back when it is deleted.
SchemeWriter *newSchemeWriter();
void deleteSchemeWriter(SchemeWriter *writer);
/// Apply a precomputed KDE `.colors` file and 18 positional ARGB palette roles (from `flutterplay_theme::kde`).
void applyScheme(SchemeWriter *writer, ::rust::Slice<const uint8_t> fileContent, ::rust::Slice<const uint32_t> paletteRoles);
/// Give the system colours back.
void restoreScheme(SchemeWriter *writer);
} // namespace Flutterplay::Shim
