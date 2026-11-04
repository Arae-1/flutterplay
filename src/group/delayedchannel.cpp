// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/delayedchannel.h"

#include <algorithm>
#include <chrono>

namespace Araeplay
{
DelayedChannel::DelayedChannel(const Clock &clock, const DelayModel::Config &config, QObject *parent)
    : QObject(parent)
    , m_clock(clock)
    , m_model(config)
{
    m_timer.setSingleShot(true);
    m_timer.setTimerType(Qt::PreciseTimer);
    connect(&m_timer, &QTimer::timeout, this, &DelayedChannel::deliverDue);
}

void DelayedChannel::post(std::function<void()> delivery)
{
    m_pending.push_back({m_model.arrivalTimeNs(m_clock.nowNs()), std::move(delivery)});
    if (m_pending.size() == 1) {
        arm();
    }
}

void DelayedChannel::arm()
{
    const qint64 waitNs = std::max<qint64>(0, m_pending.front().arrivalNs - m_clock.nowNs());
    m_timer.start(std::chrono::milliseconds((waitNs + 500'000) / 1'000'000));
}

void DelayedChannel::deliverDue()
{
    // Deliver all messages that are due. The timer has a resolution of 1 ms, so a message can be due early by < 1 ms.
    while (!m_pending.empty() && m_pending.front().arrivalNs - m_clock.nowNs() < 1'000'000) {
        auto delivery = std::move(m_pending.front().delivery);
        m_pending.pop_front();
        delivery();
    }
    if (!m_pending.empty()) {
        arm();
    }
}
} // namespace Araeplay
