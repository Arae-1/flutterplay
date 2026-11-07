// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtGlobal>

#include <optional>

namespace Araeplay
{
/// Decide how a member keeps its playback position equal to the position of the host.
///
/// The input is the position error: the actual position minus the target position.
/// A positive error means that the member is ahead of the host.
class DriftController
{
public:
    struct Config {
        qint64 toleranceNs = 5'000'000; ///< below this error the speed is normal
        qint64 seekThresholdNs = 150'000'000; ///< above this error the member seeks
        qint64 gainPeriodNs = 2'000'000'000; ///< speed change = error / gainPeriodNs
        double maxSpeedChange = 0.02;
        qint64 evaluationIntervalNs = 500'000'000;
        qint64 seekCooldownNs = 1'000'000'000;
    };

    struct Action {
        enum class Kind {
            SetSpeed,
            Seek,
        };
        Kind kind = Kind::SetSpeed;
        /// Factor for the speed of the host. For a seek, the factor is 1.0.
        double speedFactor = 1.0;
    };

    DriftController();
    explicit DriftController(const Config &config);

    /// Give the error that was measured at @p nowNs.
    /// @param canSeek false when the player cannot seek to the target now (a stream that the player has not read to there). A
    /// large error then gets the largest change of the speed, and no seek.
    /// @return the action to do, or no value when nothing changes.
    std::optional<Action> update(qint64 nowNs, qint64 errorNs, bool canSeek = true);

    /// Forget the state. Call it when the playback starts again.
    void reset();

    /// The speed factor that the last action set.
    double speedFactor() const { return m_speedFactor; }

private:
    Config m_config;
    double m_speedFactor = 1.0;
    std::optional<qint64> m_lastEvaluationNs;
    std::optional<qint64> m_lastSeekNs;
};
} // namespace Araeplay
