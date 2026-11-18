// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QLoggingCategory>

/// The reasons that a join, or a connection of a group, ends. The warnings are on by default, so the user finds them in the standard
/// error output. The lines have no join key and no secret. The category "araeplay.group.sync" is the trace of the clock sync.
Q_DECLARE_LOGGING_CATEGORY(groupLog)
