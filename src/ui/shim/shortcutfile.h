// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The group "Shortcuts" of the settings file, as the Rust object AppShortcuts reads and writes it. This header is the one that the
// bridge of the crate flutterplay_desktop includes, so it has no KConfig include. The class is in shortcutstore.h. The functions only
// call it. The rules are in flutterplay_desktop_logic::app_shortcuts.

#include <QString>

namespace Flutterplay
{
class ShortcutFile;

namespace Shim
{
bool shortcutHasEntry(const ShortcutFile &file, const QString &id);
QString shortcutValue(const ShortcutFile &file, const QString &id);
void shortcutWriteEntry(const ShortcutFile &file, const QString &id, const QString &sequence);
void shortcutDeleteEntry(const ShortcutFile &file, const QString &id);
void shortcutSync(const ShortcutFile &file);
} // namespace Shim
} // namespace Flutterplay
