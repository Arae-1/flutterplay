// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QLoggingCategory>
#include <QString>

/// Log of the group sync trace. The category is off by default.
Q_DECLARE_LOGGING_CATEGORY(groupSyncLog)

namespace Flutterplay::Shim
{
/// Write one line of the group sync trace to the category "flutterplay.group.sync" at the level debug.
/// The Rust log sink of the application calls this function. The line is written in the thread of the caller.
void groupSyncDebug(const QString &line);
} // namespace Flutterplay::Shim
