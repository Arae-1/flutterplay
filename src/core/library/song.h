// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// Format a duration as "m:ss", or as "h:mm:ss" for one hour or more.
QString formatDuration(qint64 durationMs);
} // namespace Araeplay
