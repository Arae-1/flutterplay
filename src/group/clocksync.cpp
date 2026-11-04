// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clocksync.h"

#include <algorithm>
#include <cstdlib>

namespace Araeplay
{
ClockSyncEstimator::ClockSyncEstimator() = default;

ClockSyncEstimator::ClockSyncEstimator(const Config &config)
    : m_config(config)
{
}

void ClockSyncEstimator::addSample(const ClockSample &sample)
{
    // A negative delay cannot happen with correct clocks. The sample is wrong.
    if (sample.delayNs() < 0) {
        return;
    }

    // A sample with a large delay can have a wrong offset because of the network. It cannot become the best sample
    // when better samples are in the window, so the jump check applies only to samples that are as good as the best.
    const bool precise = !m_hasEstimate || sample.delayNs() <= m_bestDelayNs + m_config.jumpLimitNs;
    const bool nearEstimate = std::abs(sample.offsetNs() - m_offsetNs) <= m_config.jumpLimitNs;
    if (!m_settled || !precise || nearEstimate) {
        m_held.clear();
        acceptSample(sample);
        return;
    }

    m_held.push_back(sample);
    if (int(m_held.size()) > m_config.jumpConfirmations) {
        m_held.pop_front();
    }
    if (int(m_held.size()) == m_config.jumpConfirmations && heldSamplesAgree()) {
        // The clock of one side really jumped. Start again with the held samples.
        m_window.assign(m_held.begin(), m_held.end());
        m_held.clear();
        m_settled = false;
        updateEstimate();
    }
}

void ClockSyncEstimator::acceptSample(const ClockSample &sample)
{
    m_window.push_back(sample);
    if (int(m_window.size()) > m_config.windowSize) {
        m_window.pop_front();
    }
    if (int(m_window.size()) == m_config.windowSize) {
        m_settled = true;
    }
    updateEstimate();
}

bool ClockSyncEstimator::heldSamplesAgree() const
{
    const auto [low, high] = std::minmax_element(m_held.begin(), m_held.end(), [](const auto &a, const auto &b) {
        return a.offsetNs() < b.offsetNs();
    });
    return high->offsetNs() - low->offsetNs() <= m_config.jumpAgreementNs;
}

void ClockSyncEstimator::updateEstimate()
{
    const auto best = std::min_element(m_window.begin(), m_window.end(), [](const auto &a, const auto &b) {
        return a.delayNs() < b.delayNs();
    });
    m_bestDelayNs = best->delayNs();

    // While the window fills, the best sample is the estimate. After that, the filter makes it smooth.
    if (!m_hasEstimate || !m_settled) {
        m_offsetNs = best->offsetNs();
    } else {
        m_offsetNs += qint64(m_config.smoothing * double(best->offsetNs() - m_offsetNs));
    }
    m_hasEstimate = true;
}
} // namespace Araeplay
