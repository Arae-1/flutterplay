// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The group "Visualiser" of the settings file, and the Qt parts of the Rust object VisualiserController. This header is the one that
// the bridge of the crate flutterplay_desktop includes, so it has no KConfig include. The class is in visualiserstore.h. The functions only
// call it, parse a colour, or give a translated text. The rules are in flutterplay_desktop_logic::visualiser.

#include <QString>

#include <cstdint>

namespace Flutterplay
{
class VisualiserFile;

namespace Shim
{
bool visualiserReadBool(const VisualiserFile &file, const QString &key, bool fallback);
int visualiserReadInt(const VisualiserFile &file, const QString &key, int fallback);
double visualiserReadDouble(const VisualiserFile &file, const QString &key, double fallback);
QString visualiserReadText(const VisualiserFile &file, const QString &key, const QString &fallback);
void visualiserWriteBool(const VisualiserFile &file, const QString &key, bool value);
void visualiserWriteInt(const VisualiserFile &file, const QString &key, int value);
void visualiserWriteDouble(const VisualiserFile &file, const QString &key, double value);
void visualiserWriteText(const VisualiserFile &file, const QString &key, const QString &value);
void visualiserSync(const VisualiserFile &file);

/// True when Qt reads the text as a colour ("#rgb", "#rrggbb", "#aarrggbb", or the name of a colour).
bool visualiserColourValid(const QString &text);
/// The colour of a text as 0xAARRGGBB. Only for a text that is a colour.
std::uint32_t visualiserColourArgb(const QString &text);
/// The translated name of a style. The number is the number of the style. An empty text for a number that is not a style.
QString visualiserStyleName(int style);
} // namespace Shim
} // namespace Flutterplay
