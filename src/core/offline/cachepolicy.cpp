// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/cachepolicy.h"

#include <QtGlobal>

namespace Araeplay
{
qint64 CachePolicy::bytesToFree(qint64 usedBytes, qint64 incomingBytes) const
{
    return qMax<qint64>(0, usedBytes + incomingBytes - maxBytes);
}
} // namespace Araeplay
