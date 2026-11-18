// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/theme/dynamiccolors.h"

#include <QByteArray>
#include <QPalette>

namespace Araeplay::KdeColorScheme
{
/// The text of a colour scheme file of KDE (the format of the files "*.colors") for a scheme. The platform theme of Kirigami and the
/// styles of the desktop read colours from such a file, so each colour set of each window follows it.
/// All colour sets and the effects for the disabled state are in the file, so no value comes from a default.
QByteArray fileContent(const DynamicColors::Scheme &scheme, const QString &name);

/// The application palette for a scheme. It is for the parts that read the palette of Qt and not the colour sets of KDE.
QPalette palette(const DynamicColors::Scheme &scheme);
} // namespace Araeplay::KdeColorScheme
