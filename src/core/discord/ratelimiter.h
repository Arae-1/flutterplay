// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QtGlobal>

namespace Araeplay
{
/// A sliding window: at most "count" events in "windowMs" milliseconds. Discord lets a client update its activity 5 times in 20 seconds.
/// The class has no clock. The caller gives the time of each call.
class RateLimiter
{
public:
    RateLimiter(int count, qint64 windowMs)
        : m_count(count)
        , m_windowMs(windowMs)
    {
    }

    /// The time in milliseconds until the next event is allowed. 0 when it is allowed now.
    qint64 waitMs(qint64 nowMs)
    {
        prune(nowMs);
        if (m_times.size() < m_count) {
            return 0;
        }
        return m_times.at(m_times.size() - m_count) + m_windowMs - nowMs;
    }

    void record(qint64 nowMs)
    {
        prune(nowMs);
        m_times.append(nowMs);
    }

private:
    void prune(qint64 nowMs)
    {
        while (!m_times.isEmpty() && m_times.first() + m_windowMs <= nowMs) {
            m_times.removeFirst();
        }
    }

    int m_count;
    qint64 m_windowMs;
    QList<qint64> m_times;
};
} // namespace Araeplay
