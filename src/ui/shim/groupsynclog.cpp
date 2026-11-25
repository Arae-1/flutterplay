// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/groupsynclog.h"

Q_LOGGING_CATEGORY(groupSyncLog, "araeplay.group.sync", QtWarningMsg)

namespace Araeplay::Shim
{
void groupSyncDebug(const QString &line)
{
    qCDebug(groupSyncLog).noquote() << line;
}
} // namespace Araeplay::Shim
