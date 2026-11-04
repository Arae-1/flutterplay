// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtGlobal>

#include <random>

namespace Araeplay
{
/// Model of the delay of one direction of a network link, for the tests and the sync test tool.
/// Each message gets a fixed delay plus a random delay from 0 to the jitter value.
/// A message never arrives before an earlier message, like on a TCP connection.
class DelayModel
{
public:
    struct Config {
        qint64 delayNs = 0;
        qint64 jitterNs = 0;
        quint64 seed = 1;
    };

    explicit DelayModel(const Config &config);

    /// Return the time at which a message that is sent at @p sendTimeNs arrives.
    qint64 arrivalTimeNs(qint64 sendTimeNs);

private:
    Config m_config;
    std::mt19937_64 m_random;
    qint64 m_lastArrivalNs = 0;
};
} // namespace Araeplay
