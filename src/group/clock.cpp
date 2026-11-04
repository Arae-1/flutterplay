// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clock.h"

#include <ctime>

namespace Araeplay
{
qint64 SystemClock::nowNs() const
{
    timespec time{};
    clock_gettime(CLOCK_MONOTONIC_RAW, &time);
    return qint64(time.tv_sec) * 1'000'000'000 + time.tv_nsec;
}

SkewedClock::SkewedClock(const Clock &base, qint64 offsetNs, double driftPpm)
    : m_base(base)
    , m_offsetNs(offsetNs)
    , m_rate(1.0 + driftPpm * 1e-6)
{
}

qint64 SkewedClock::nowNs() const
{
    return m_offsetNs + qint64(double(m_base.nowNs()) * m_rate);
}
} // namespace Araeplay
