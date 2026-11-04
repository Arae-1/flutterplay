// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/delaymodel.h"

#include <algorithm>

namespace Araeplay
{
DelayModel::DelayModel(const Config &config)
    : m_config(config)
    , m_random(config.seed)
{
}

qint64 DelayModel::arrivalTimeNs(qint64 sendTimeNs)
{
    qint64 delayNs = m_config.delayNs;
    if (m_config.jitterNs > 0) {
        delayNs += std::uniform_int_distribution<qint64>(0, m_config.jitterNs)(m_random);
    }
    m_lastArrivalNs = std::max(m_lastArrivalNs, sendTimeNs + delayNs);
    return m_lastArrivalNs;
}
} // namespace Araeplay
