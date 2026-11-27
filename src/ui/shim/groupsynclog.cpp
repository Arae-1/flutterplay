// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/groupsynclog.h"

Q_LOGGING_CATEGORY(groupSyncLog, "flutterplay.group.sync", QtWarningMsg)

namespace Flutterplay::Shim
{
void groupSyncDebug(const QString &line)
{
    qCDebug(groupSyncLog).noquote() << line;
}
} // namespace Flutterplay::Shim
