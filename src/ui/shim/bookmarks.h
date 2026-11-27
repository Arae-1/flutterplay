// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object Bookmarks (the msgids of bookmarks.cpp, the same contexts). The rules are in
// flutterplay_desktop_logic::bookmarks.

#include <QString>

namespace Flutterplay::Shim
{
/// The error of a write in offline mode.
QString bookmarkOfflineText();
/// The error when the host controls the queue of the group and the device cannot play a bookmark.
QString bookmarkHostControlsText();
/// The message after a bookmark is saved.
QString bookmarkSavedText();
/// The message after a bookmark is deleted.
QString bookmarkDeletedText();
} // namespace Flutterplay::Shim
