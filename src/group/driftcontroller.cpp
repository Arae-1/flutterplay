// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/driftcontroller.h"

#include <QtMath>

#include <algorithm>
#include <cstdlib>

namespace Araeplay
{
DriftController::DriftController() = default;

DriftController::DriftController(const Config &config)
    : m_config(config)
{
}

void DriftController::reset()
{
    m_speedFactor = 1.0;
    m_lastEvaluationNs.reset();
    m_lastSeekNs.reset();
}

std::optional<DriftController::Action> DriftController::update(qint64 nowNs, qint64 errorNs, bool canSeek)
{
    if (canSeek && std::abs(errorNs) > m_config.seekThresholdNs) {
        if (m_lastSeekNs && nowNs - *m_lastSeekNs < m_config.seekCooldownNs) {
            return std::nullopt;
        }
        m_lastSeekNs = nowNs;
        m_lastEvaluationNs = nowNs;
        m_speedFactor = 1.0;
        return Action{Action::Kind::Seek, 1.0};
    }

    if (m_lastEvaluationNs && nowNs - *m_lastEvaluationNs < m_config.evaluationIntervalNs) {
        return std::nullopt;
    }
    m_lastEvaluationNs = nowNs;

    double factor = 1.0;
    if (std::abs(errorNs) >= m_config.toleranceNs) {
        const double change = double(errorNs) / double(m_config.gainPeriodNs);
        factor = 1.0 - std::clamp(change, -m_config.maxSpeedChange, m_config.maxSpeedChange);
    }
    if (qFuzzyCompare(factor, m_speedFactor)) {
        return std::nullopt;
    }
    m_speedFactor = factor;
    return Action{Action::Kind::SetSpeed, factor};
}
} // namespace Araeplay
