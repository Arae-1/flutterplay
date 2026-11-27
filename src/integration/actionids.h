// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

namespace Flutterplay
{
/// Identifiers of the actions that the desktop integration exposes.
/// The global shortcut registry and the MPRIS controls use the same ids.
QStringList globalActionIds();
} // namespace Flutterplay
