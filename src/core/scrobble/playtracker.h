// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QObject>
#include <QTimer>

#include <functional>
#include <optional>

namespace Araeplay
{
/// Counts how much of a song really plays, and tells when the play counts as a scrobble (see isScrobbleDue()).
///
/// The tracker knows nothing about the player. The owner tells it three things: a play begins (begin()), the audio
/// runs or does not run (setRunning()), and the play ends (end()). Only the time in which the audio runs counts.
/// So a pause adds no time, and a seek adds or removes none. The time is the time in the song: a wall time of one second adds
/// one second at the speed 1, two seconds at the speed 2, and half a second at the speed 0.5 (setSpeed()). So a song counts
/// at the same part of the song at each speed.
///
/// A play begins when the audio of its song runs for the first time. Then the tracker sends playStarted(), and the
/// time of that moment is the time of the play. A play whose audio never runs (a song that fails to load) sends
/// nothing. The signal playCounted() comes once for each play, in the first check after the threshold. The tracker checks once
/// a second while the audio runs, and when the audio stops or the play ends.
///
/// A song that plays again is a new play: the owner calls begin() again.
class PlayTracker : public QObject
{
    Q_OBJECT

public:
    /// The two clocks of the tracker. The time of a play is a time of the day. The length of a play is the difference of
    /// two readings of a clock that does not jump, so that a change of the system time does not change it.
    struct Clock {
        std::function<qint64()> monotonicMs;
        std::function<qint64()> epochMs;

        static Clock system();
    };

    explicit PlayTracker(Clock clock = Clock::system(), QObject *parent = nullptr);

    /// A play of a song begins. A play that is still open ends first. A song without an id is no play.
    void begin(const Song &song);
    /// The audio of the open play runs, or it does not run (pause, load, stop). Also true or false when no play is open:
    /// the tracker keeps the value for the next play.
    void setRunning(bool running);
    /// The playback speed. The factor changes the time that a run adds. A change while the audio runs counts the earlier part
    /// with the old speed.
    void setSpeed(double speed);
    /// The open play ends: it stopped, or the song ended and nothing follows. Nothing happens when no play is open.
    void end();
    /// Check the time that the open play has run. The tracker calls this itself. It is public for tests with a fake clock.
    void check();

    bool hasPlay() const
    {
        return m_play.has_value();
    }
    /// The time in the song in milliseconds that the audio of the open play has played. 0 when no play is open.
    qint64 playedMs() const;

Q_SIGNALS:
    /// The audio of a play runs for the first time. "startedAtMs" is the time of the day, in milliseconds since 1 January 1970.
    void playStarted(const Song &song, qint64 startedAtMs);
    /// A play has run long enough to count. "startedAtMs" is the same value as in playStarted().
    void playCounted(const Song &song, qint64 startedAtMs);

private:
    struct Play {
        Song song;
        bool started = false; ///< The audio has run, and playStarted() is out.
        bool counted = false;
        qint64 startedAtMs = 0;
        double ranMs = 0; ///< The time in the song of the finished runs.
        qint64 runSinceMs = 0; ///< The reading of the clock at the start of the current run. Only valid while the audio runs.
    };

    /// Add the current run to the time of the play.
    void closeRun();
    void startRun();

    Clock m_clock;
    std::optional<Play> m_play;
    bool m_running = false;
    double m_speed = 1.0;
    QTimer m_timer;
};
} // namespace Araeplay
