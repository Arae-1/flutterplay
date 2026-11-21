// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/scrobbler.h"

#include <KLocalizedString>

namespace Araeplay::Shim
{
QString scrobbleStorageText(const QString &reason)
{
    return i18nc("@info", "Plays cannot be saved for the server: %1", reason);
}
} // namespace Araeplay::Shim
