// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object Bookmarks (the msgids of bookmarks.cpp, the same contexts). The rules are in
// araeplay_desktop_logic::bookmarks.

#include <QString>

namespace Araeplay::Shim
{
/// The error of a write in offline mode.
QString bookmarkOfflineText();
/// The message after a bookmark is saved.
QString bookmarkSavedText();
/// The message after a bookmark is deleted.
QString bookmarkDeletedText();
} // namespace Araeplay::Shim
