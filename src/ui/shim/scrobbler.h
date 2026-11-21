// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The text of a storage failure of the Rust object Scrobbler (the msgid of scrobbler.cpp, the same context). The rules are in
// araeplay_desktop_logic::scrobbler.

#include <QString>

namespace Araeplay::Shim
{
/// The message when plays cannot be saved for the server. The reason is the text of the failure.
QString scrobbleStorageText(const QString &reason);
} // namespace Araeplay::Shim
