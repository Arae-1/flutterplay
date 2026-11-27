// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The Qt calls of the Rust object AppShortcuts: the key sequences of Qt (QKeySequence), the translated labels, and the row map of
// the list. The shim has no rule of the shortcuts; the rules are in flutterplay_desktop_logic::app_shortcuts.

#include <QString>
#include <QVariant>

#include <cstdint>

namespace Flutterplay::Shim
{
/// The portable text of a key sequence, as Qt writes it. The text is trimmed first. An empty text gives an empty text.
QString normalizeSequence(const QString &text);

/// The portable key sequence of a key press. Empty for a bare modifier key (see the C++ class AppShortcuts before the port).
QString keySequenceFromEvent(std::int32_t key, std::int32_t modifiers);

/// The translated label of an action. Empty for an id that is not an action.
QString shortcutLabel(const QString &id);

/// The map of one row of the list `entries`: the keys id, label, sequence, defaultSequence, and isDefault.
QVariant shortcutEntry(const QString &id, const QString &label, const QString &sequence, const QString &defaultSequence, bool isDefault);
} // namespace Flutterplay::Shim
