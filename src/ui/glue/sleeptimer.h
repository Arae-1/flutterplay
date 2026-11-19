// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QString>
#include <QTimer>

#include <chrono>
#include <functional>

namespace Araeplay
{
class GroupPlayback;
class MpvPlayer;
class PlaybackController;
class PlaybackModes;
class PlayQueueModel;
class Playback;

/// The sleep timer: it pauses the playback later.
///
/// Modes:
/// - Time: the playback pauses after a length of time. The timer counts wall-clock time. A pause of the playback does not stop it.
///   The volume of this device fades to silence over the last kFadeMs of the time. Then the timer pauses the playback and sets the volume back.
///   The fade changes the volume of the player only. The volume of the user (PlaybackController::volume()) and the ReplayGain stay as they are.
/// - EndOfSong, EndOfAlbum, EndOfQueue: the playback pauses at the end of the song that plays, at the end of the last song of its album in the
///   queue, or at the end of the queue. The object uses the play mode "stop after current song" of the queue for this, so the next song never
///   starts, and it sets the mode only for a song that ends the scope. The mode of the user is not changed when the object does not need it.
///   When the user clears the mode while it waits for the end, the timer ends.
///
/// Every stop goes through the normal transport command (PlaybackController::pause(), or the end of a song), so the signals of the
/// controller, and so the MPRIS state, are the same as for a stop of the user.
/// Group: a pause is a command of the group (PlaybackController::pause() calls the transport delegate). A device that cannot control the group
/// (mode 2, no host) cannot start a timer. The modes for the end of a song need the queue of the device, so they are not available in a group,
/// and a group that starts ends such a timer.
/// The timer is not stored. It ends with the application.
class SleepTimer : public QObject
{
    Q_OBJECT
    Q_PROPERTY(Mode mode READ mode NOTIFY modeChanged)
    /// True while a timer waits (the mode is not Off).
    Q_PROPERTY(bool active READ isActive NOTIFY modeChanged)
    /// The seconds until the end of a timer of the mode Time, rounded up. 0 for the other modes.
    Q_PROPERTY(int remainingSeconds READ remainingSeconds NOTIFY remainingChanged)
    /// The time that is left as "m:ss" or "h:mm:ss". Empty for the modes that wait for the end of a song.
    Q_PROPERTY(QString remainingText READ remainingText NOTIFY remainingChanged)
    /// A short form of remainingText for a small badge: "45s", "23m", or "1h05". Empty for the modes that wait for the end of a song.
    Q_PROPERTY(QString badgeText READ badgeText NOTIFY remainingChanged)
    /// One line for a tooltip: what the timer waits for. Empty when no timer waits.
    Q_PROPERTY(QString statusText READ statusText NOTIFY remainingChanged)
    /// True while the volume fades out.
    Q_PROPERTY(bool fading READ isFading NOTIFY fadingChanged)
    /// True when a timer of the mode Time can start: the device is not in a group, or it can control the group.
    Q_PROPERTY(bool timeAvailable READ timeAvailable NOTIFY availabilityChanged)
    /// True when a timer for the end of a song, an album, or the queue can start: the device is not in a group.
    Q_PROPERTY(bool endAvailable READ endAvailable NOTIFY availabilityChanged)
    /// The minutes of the timer that toggle() starts: the last length that was set.
    Q_PROPERTY(int lastMinutes READ lastMinutes NOTIFY lastMinutesChanged)

public:
    enum Mode {
        Off,
        Time,
        EndOfSong,
        EndOfAlbum,
        EndOfQueue,
    };
    Q_ENUM(Mode)

    /// The length of the fade at the end of a timer of the mode Time.
    static constexpr std::chrono::milliseconds kFade{5000};
    /// The time that the volume of the player stays low after the pause, so no sound of the pause leaks. A play of the user ends it at once.
    static constexpr std::chrono::milliseconds kRestoreDelay{500};
    static constexpr int kDefaultMinutes = 30;
    static constexpr int kMinMinutes = 1;
    static constexpr int kMaxMinutes = 720;

    /// The playback object must be initialized and must outlive the timer.
    explicit SleepTimer(Playback *playback, QObject *parent = nullptr);
    ~SleepTimer() override;

    Mode mode() const
    {
        return m_mode;
    }
    bool isActive() const
    {
        return m_mode != Off;
    }
    int remainingSeconds() const
    {
        return m_remainingSeconds;
    }
    QString remainingText() const;
    QString badgeText() const;
    QString statusText() const;
    bool isFading() const
    {
        return m_fading;
    }
    bool timeAvailable() const;
    bool endAvailable() const;
    int lastMinutes() const
    {
        return m_lastMinutes;
    }

    /// For tests: replace the function that sets the volume of the player. The argument is the volume in percent.
    void setVolumeSink(std::function<void(double)> sink);
    /// For tests: the length of the fade. A negative value or a value above kFade does nothing.
    void setFadeDuration(std::chrono::milliseconds fade);

    /// Start a timer of the mode Time. A running timer is replaced. The minutes stay from kMinMinutes to kMaxMinutes.
    /// The call does nothing when timeAvailable() is false.
    Q_INVOKABLE void startMinutes(int minutes);
    /// Start a timer of the mode Time with an exact length. The call does nothing when timeAvailable() is false or the length is not positive.
    void start(std::chrono::milliseconds length);
    /// Start a timer that waits for the end of the song, of the album, or of the queue. A running timer is replaced.
    /// The call does nothing when endAvailable() is false, or when the mode is not one of the three modes.
    Q_INVOKABLE void startAtEnd(Araeplay::SleepTimer::Mode mode);
    /// End the timer. The volume goes back at once, and the playback goes on.
    Q_INVOKABLE void cancel();
    /// For the global shortcut: cancel a timer that waits, or else start a timer of lastMinutes().
    Q_INVOKABLE void toggle();

Q_SIGNALS:
    void modeChanged();
    void remainingChanged();
    void fadingChanged();
    void availabilityChanged();
    void lastMinutesChanged();
    /// The timer has paused the playback, or the playback had ended at the end of the time. The mode is Off already.
    void finished();

private:
    void tick();
    /// End the timer at its time. "pause" is true when the timer has to pause the playback.
    void finish(bool pause);
    /// End the timer without a stop and give the volume back.
    void reset();
    void setMode(Mode mode);
    void setFading(bool fading);
    void setRemainingSeconds(int seconds);
    /// Send the volume of the user, times the factor, to the player.
    void applyVolume(double factor);
    void restoreVolume();
    /// The modes for the end: set or clear "stop after current song" for the song that plays now.
    void rearm();
    /// True when the song that plays now is the last song of the scope of the mode.
    bool endsScope() const;
    void handleStopFlagChanged();
    void handleGroupChanged();
    void disarm();

    PlaybackController *m_controller;
    PlayQueueModel *m_queue;
    PlaybackModes *m_modes;
    GroupPlayback *m_group;

    std::function<void(double)> m_setOutputVolume;
    Mode m_mode = Off;
    std::chrono::milliseconds m_fadeLength = kFade;
    std::chrono::milliseconds m_length{0};
    QElapsedTimer m_clock;
    QTimer m_tick;
    QTimer m_restoreTimer;
    int m_remainingSeconds = 0;
    int m_lastMinutes = kDefaultMinutes;
    bool m_fading = false;
    /// The player volume is below the volume of the user, and restoreVolume() has to bring it back.
    bool m_volumeLowered = false;
    /// The timer has set the mode "stop after current song", or needs it.
    bool m_armed = false;
    /// The object changes the mode "stop after current song" itself now.
    bool m_arming = false;
};
} // namespace Araeplay
