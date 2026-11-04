// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtGlobal>

#include <deque>

namespace Araeplay
{
/// One round trip of a ping and an answer, with the times of both clocks.
/// @c t1 and @c t4 are on the clock of the member. @c t2 and @c t3 are on the clock of the host.
struct ClockSample {
    qint64 t1 = 0;
    qint64 t2 = 0;
    qint64 t3 = 0;
    qint64 t4 = 0;

    /// Time on the host clock minus time on the member clock, in nanoseconds (NTP method).
    qint64 offsetNs() const { return ((t2 - t1) + (t3 - t4)) / 2; }
    /// Time that the messages spent in the network, in nanoseconds.
    qint64 delayNs() const { return (t4 - t1) - (t3 - t2); }
};

/// Estimate of the offset between the clock of the host and the clock of the member.
///
/// The estimator keeps the latest samples and uses the one with the lowest delay.
/// It smooths the result with a low-pass filter.
/// Before the window is full, every sample counts. After that, a precise sample (its delay is not much larger
/// than the best delay) that is more than the jump limit away from the estimate is held back.
/// The estimate moves to the new value only when the last three held samples agree with each other.
class ClockSyncEstimator
{
public:
    struct Config {
        int windowSize = 8;
        double smoothing = 0.1; ///< weight of a new best sample in the low-pass filter
        qint64 jumpLimitNs = 5'000'000;
        int jumpConfirmations = 3;
        qint64 jumpAgreementNs = 2'000'000; ///< the held samples must be this close to each other
    };

    ClockSyncEstimator();
    explicit ClockSyncEstimator(const Config &config);

    void addSample(const ClockSample &sample);

    /// True when the window was full once. The estimate is then reliable.
    bool isSettled() const { return m_settled; }
    bool hasEstimate() const { return m_hasEstimate; }
    /// Time on the host clock minus time on the member clock, in nanoseconds.
    qint64 offsetNs() const { return m_offsetNs; }
    /// The delay of the sample that gave the best result, in nanoseconds.
    qint64 bestDelayNs() const { return m_bestDelayNs; }

    qint64 hostToLocal(qint64 hostTimeNs) const { return hostTimeNs - m_offsetNs; }
    qint64 localToHost(qint64 localTimeNs) const { return localTimeNs + m_offsetNs; }

private:
    void acceptSample(const ClockSample &sample);
    bool heldSamplesAgree() const;
    void updateEstimate();

    Config m_config;
    std::deque<ClockSample> m_window;
    std::deque<ClockSample> m_held;
    bool m_settled = false;
    bool m_hasEstimate = false;
    qint64 m_offsetNs = 0;
    qint64 m_bestDelayNs = 0;
};
} // namespace Araeplay
