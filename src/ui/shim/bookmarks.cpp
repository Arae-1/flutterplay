// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/bookmarks.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
QString bookmarkOfflineText()
{
    return i18nc("@info:status", "Not available in offline mode");
}

QString bookmarkHostControlsText()
{
    return i18nc("@info:status", "The host controls the queue of this group.");
}

QString bookmarkSavedText()
{
    return i18nc("@info", "Bookmark saved.");
}

QString bookmarkDeletedText()
{
    return i18nc("@info", "Bookmark deleted.");
}
} // namespace Flutterplay::Shim
