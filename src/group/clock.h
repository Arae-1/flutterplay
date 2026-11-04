// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtGlobal>

namespace Araeplay
{
/// A source of time in nanoseconds. Only the difference between two values has a meaning.
class Clock
{
public:
    virtual ~Clock() = default;
    virtual qint64 nowNs() const = 0;
};

/// The raw monotonic clock of the system (CLOCK_MONOTONIC_RAW). The clock does not follow time corrections.
class SystemClock : public Clock
{
public:
    qint64 nowNs() const override;
};

/// A clock for a simulated device. It has a start offset and a constant rate error against a base clock.
/// The sync test tool uses it to give each simulated device its own time.
class SkewedClock : public Clock
{
public:
    /// @param base the clock to follow. The object must stay valid as long as this clock is in use.
    /// @param offsetNs value that this clock shows when the base clock shows 0
    /// @param driftPpm rate error in parts per million. A positive value is a fast clock.
    SkewedClock(const Clock &base, qint64 offsetNs, double driftPpm);

    qint64 nowNs() const override;

private:
    const Clock &m_base;
    qint64 m_offsetNs;
    double m_rate;
};

/// A clock that only changes when the test sets it.
class ManualClock : public Clock
{
public:
    qint64 nowNs() const override { return m_nowNs; }
    void setNowNs(qint64 nowNs) { m_nowNs = nowNs; }
    void advanceNs(qint64 deltaNs) { m_nowNs += deltaNs; }

private:
    qint64 m_nowNs = 0;
};
} // namespace Araeplay
