// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The text of a storage failure of the Rust object Scrobbler (the msgid of scrobbler.cpp, the same context). The rules are in
// flutterplay_desktop_logic::scrobbler.

#include <QString>

namespace Flutterplay::Shim
{
/// The message when plays cannot be saved for the server. The reason is the text of the failure.
QString scrobbleStorageText(const QString &reason);
/// Let the event loop run for a short time. The end of the program waits for the writes in flight, and the answers come while
/// the loop runs (the C++ class waits in a nested event loop too).
void processEventsBriefly();
} // namespace Flutterplay::Shim
