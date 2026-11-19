// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/barlevels.h"

#include <algorithm>
#include <cmath>

namespace Araeplay
{
float BarLevels::heightFromDb(float db)
{
    if (std::isnan(db)) {
        return 0.0F;
    }
    return std::clamp((db - kFloorDb) / (kCeilingDb - kFloorDb), 0.0F, 1.0F);
}

void BarLevels::update(const AnalysisFrame &frame, double seconds)
{
    std::array<float, kBars> targets{};
    for (int bar = 0; bar < kBars; ++bar) {
        targets[bar] = heightFromDb(frame.bandDb[bar]);
    }
    approach(targets, seconds);
}

void BarLevels::fall(double seconds)
{
    approach({}, seconds);
}

void BarLevels::reset()
{
    m_heights.fill(0.0F);
}

void BarLevels::approach(const std::array<float, kBars> &targets, double seconds)
{
    seconds = std::max(seconds, 0.0);
    const auto attack = static_cast<float>(1.0 - std::exp(-seconds / kAttackSeconds));
    const auto release = static_cast<float>(1.0 - std::exp(-seconds / kReleaseSeconds));
    for (int bar = 0; bar < kBars; ++bar) {
        const float target = targets[bar];
        float &height = m_heights[bar];
        height += (target - height) * (target > height ? attack : release);
        if (height < kSnapToZero && target == 0.0F) {
            height = 0.0F;
        }
    }
}

QList<float> BarLevels::heightList() const
{
    return QList<float>(m_heights.begin(), m_heights.end());
}

bool BarLevels::isSilent() const
{
    return std::all_of(m_heights.begin(), m_heights.end(), [](float height) {
        return height == 0.0F;
    });
}
} // namespace Araeplay
