// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/playbackstate.h"

#include <QByteArray>
#include <QObject>
#include <QString>

#include <atomic>
#include <initializer_list>
#include <optional>

struct mpv_handle;
struct mpv_event_property;

namespace Araeplay
{
/// Wrapper of one libmpv handle.
///
/// The object must live in one thread, and all member functions must run in that thread.
/// The commands run asynchronously. A failed command is reported with errorOccurred().
/// The wrapper sets vid=no, audio-display=no, gapless-audio=yes, idle=yes, and keep-open=no.
class MpvPlayer : public QObject
{
    Q_OBJECT

public:
    struct Options {
        /// Value for the mpv option "ao", for example "null". An empty value selects the default output.
        QString audioOutput;
        /// Value for the mpv option "audio-device". An empty value selects the default device.
        QString audioDevice;
    };

    /// Why a file ended.
    enum class EndReason {
        EndOfFile,
        Stopped,
        Error,
    };
    Q_ENUM(EndReason)

    explicit MpvPlayer(QObject *parent = nullptr);
    ~MpvPlayer() override;

    /// Create the mpv handle. The function must be called once, before any other function.
    /// @return false on failure. The error text is then in @p error.
    bool initialize(const Options &options, QString *error = nullptr);

    /// Replace the current file with @p url and start to play it, or hold it paused.
    void load(const QString &url, bool startPaused = false);
    /// Add @p url to the end of the playlist, so that mpv plays it without a gap after the current file.
    void append(const QString &url);
    void stop();

    void setPaused(bool paused);
    /// Seek to an exact position in the current file.
    void seek(double seconds);
    /// Set the playback speed. The pitch stays the same.
    void setSpeed(double speed);
    /// Set the volume. 0 is silent and 100 is the volume of the file.
    void setVolume(double percent);

    PlaybackState state() const { return m_state; }
    /// Duration of the current file in seconds, or no value when it is not known.
    std::optional<double> duration() const { return m_duration; }

    /// Read the audio position in seconds from mpv now. The value includes the delay of the audio driver.
    /// The function waits for mpv. No value is returned when no audio plays.
    std::optional<double> audioPts() const;
    /// Read the normal playback position in seconds from mpv now.
    std::optional<double> timePos() const;
    /// Read the playback speed from mpv now.
    std::optional<double> speed() const;

Q_SIGNALS:
    void stateChanged(Araeplay::PlaybackState state);
    void durationChanged(std::optional<double> seconds);
    /// The file is ready to play. Seeking is possible.
    void fileLoaded();
    /// A seek, or a start after a load, is finished and the audio plays again from the new position.
    void playbackRestarted();
    void fileEnded(Araeplay::MpvPlayer::EndReason reason);
    void positionChanged(double seconds);
    void errorOccurred(const QString &message);

private:
    void processEvents();
    void handlePropertyChange(const mpv_event_property &property);
    void setState();
    void sendCommand(const std::initializer_list<QByteArray> &arguments);
    void setOption(const char *name, const QByteArray &value);
    std::optional<double> readDouble(const char *name) const;
    static void wakeup(void *self);

    mpv_handle *m_handle = nullptr;
    std::atomic_bool m_wakeupPending = false;
    bool m_fileLoaded = false;
    bool m_loading = false;
    bool m_paused = false;
    PlaybackState m_state = PlaybackState::Stopped;
    std::optional<double> m_duration;
};
} // namespace Araeplay
