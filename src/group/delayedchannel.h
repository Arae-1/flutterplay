// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/clock.h"
#include "group/delaymodel.h"

#include <QObject>
#include <QTimer>

#include <deque>
#include <functional>

namespace Araeplay
{
/// One direction of a simulated network link. A call to post() runs the function later, after the modelled delay.
/// The timer has a resolution of 1 ms, so the real delay differs from the model by up to 1 ms.
class DelayedChannel : public QObject
{
    Q_OBJECT

public:
    /// @param clock the clock for the arrival times. The object must stay valid as long as this channel exists.
    DelayedChannel(const Clock &clock, const DelayModel::Config &config, QObject *parent = nullptr);

    void post(std::function<void()> delivery);

private:
    struct Pending {
        qint64 arrivalNs;
        std::function<void()> delivery;
    };

    void deliverDue();
    void arm();

    const Clock &m_clock;
    DelayModel m_model;
    std::deque<Pending> m_pending;
    QTimer m_timer;
};
} // namespace Araeplay
