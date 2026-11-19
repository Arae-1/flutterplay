// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/audioanalysis.h"

#include <QList>

#include <array>

namespace Araeplay
{
/// The heights of the bars of a visualiser, from the levels of the audio filter (AnalysisFrame).
///
/// A band level in dB becomes a height from 0 to 1 on a scale of dB. The height rises fast and falls slower, so a bar does not flicker.
/// The class has no clock and no thread: the caller gives the time since the last call. All functions are pure in this sense.
class BarLevels
{
public:
    static constexpr int kBars = AnalysisFrame::kBands;
    /// The level that has the height 0 and the level that has the height 1, in dB relative to full scale. The level of a band
    /// of music is far below the level of the whole signal, so the scale ends at -15 dB.
    static constexpr float kFloorDb = -70.0F;
    static constexpr float kCeilingDb = -15.0F;
    /// The time constants of the smoothing in seconds. A bar reaches 63% of a new higher value after the attack time,
    /// and it falls 63% of the way to a lower value after the release time.
    static constexpr double kAttackSeconds = 0.03;
    static constexpr double kReleaseSeconds = 0.22;
    /// A height below this value is 0.
    static constexpr float kSnapToZero = 0.004F;

    /// The height of a level: 0 at or below the floor, 1 at or above the ceiling, linear in dB between them.
    /// A value that is not a number gives 0.
    static float heightFromDb(float db);

    /// Take the levels of one block. @p seconds is the time since the last update or fall() call. The value is not negative.
    void update(const AnalysisFrame &frame, double seconds);
    /// Let the bars fall as for a block of silence.
    void fall(double seconds);
    /// Set all heights to 0.
    void reset();

    const std::array<float, kBars> &heights() const
    {
        return m_heights;
    }
    /// The heights as a list, for the user interface.
    QList<float> heightList() const;
    /// True when all heights are 0.
    bool isSilent() const;

private:
    void approach(const std::array<float, kBars> &targets, double seconds);

    std::array<float, kBars> m_heights{};
};
} // namespace Araeplay
