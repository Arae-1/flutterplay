// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtTypes>

namespace Araeplay
{
/// Size limit of the automatic track cache.
struct CachePolicy {
    qint64 maxBytes = 0;

    /// Return the number of bytes that the cache must free before it can store a new file.
    /// Return 0 when the new file fits.
    qint64 bytesToFree(qint64 usedBytes, qint64 incomingBytes) const;
};
} // namespace Araeplay
