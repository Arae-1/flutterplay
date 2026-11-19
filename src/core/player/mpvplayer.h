// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/audioanalysis.h"
#include "core/player/equalizer.h"
#include "core/player/playbackstate.h"
#include "core/player/streaminfo.h"

#include <QByteArray>
#include <QList>
#include <QMap>
#include <QObject>
#include <QString>
#include <QTimer>

#include <atomic>
#include <cstdint>
#include <initializer_list>
#include <optional>

struct mpv_handle;
struct mpv_event;
struct mpv_event_property;

namespace Araeplay
{
/// Wrapper of one libmpv handle.
///
/// The object must live in one thread, and all member functions must run in that thread.
/// The commands run asynchronously. A failed command is reported with errorOccurred().
/// The wrapper sets vid=no, audio-display=no, gapless-audio=yes, prefetch-playlist=yes, idle=yes, and keep-open=no.
///
/// Gapless playback: the player keeps at most one file after the current file in the mpv playlist
/// (setNext()). When the current file ends, mpv goes on with that file at once, and fileEnded() has
/// "continues" set. The state of the player does not leave Playing in this case.
/// The commands that change the playlist run in mpv later than the call. The player reads the replies of mpv, which
/// come in the same order as the events of mpv. So "continues" tells what mpv did, also when the playlist changed
/// in the moment that the file ended.
class MpvPlayer : public QObject
{
    Q_OBJECT

public:
    struct Options {
        /// Value for the mpv option "ao", for example "null". An empty value selects the default output.
        QString audioOutput;
        /// Value for the mpv option "audio-device". An empty value selects the default device.
        QString audioDevice;
        /// More mpv options by name. This is for tests: an option set here wins over the options that the wrapper sets.
        QMap<QString, QString> extraOptions;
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
    /// @p gainDb is the gain of this file in dB (see setGain()).
    void load(const QString &url, bool startPaused = false, double gainDb = 0.0);
    /// Set the file that mpv plays without a gap after the current file. This replaces an earlier next file.
    /// An empty @p url removes the next file. The call has no effect when no file is loaded.
    /// @p id is a name for the next file. fileEnded() gives it back when mpv goes on with that file.
    /// @p gainDb is the gain of that file. mpv sets it when it starts the file, so the gain of the next song starts with the song.
    void setNext(const QString &url, const QString &id = QString(), double gainDb = 0.0);
    /// True after setNext() with an address, until the next file is removed, replaced, or played.
    bool hasNext() const { return m_nextRequested; }
    void stop();

    void setPaused(bool paused);
    /// Seek to an exact position in the current file.
    void seek(double seconds);
    /// Set the playback speed. mpv accepts 0.01 to 100. The speed is a property of the player, not of one file, so it stays
    /// for the next files. The pitch stays the same while pitch correction is on (see setPitchCorrection()).
    void setSpeed(double speed);
    /// Switch the pitch correction on or off. On: mpv inserts the filter "scaletempo2" when the speed is not 1, so the pitch
    /// stays the same. Off: the pitch changes with the speed. The filter mutes the audio for a speed below 0.25 and above 8.
    void setPitchCorrection(bool enabled);
    /// Set the volume. 0 is silent and 100 is the volume of the file.
    void setVolume(double percent);
    /// Mute the output. The volume stays as it is.
    void setMuted(bool muted);
    /// Set the gain of the file that plays now, in dB. It is the mpv option "volume-gain", which mpv applies on top of the
    /// volume, and it is only for this file: mpv sets the old value again when the file ends. The gain of the next file comes with
    /// setNext(). A change while the file plays is live, so the stream does not restart. When no file is loaded, the player
    /// writes the gain when the file has loaded.
    void setGain(double db);
    double gain() const { return m_gainDb; }
    /// Read the gain that mpv applies to the current file from mpv now, in dB. The function waits for mpv.
    std::optional<double> appliedGain() const;

    /// Set the equalizer. A change while a file plays goes to the live filters of mpv, so the stream does not restart
    /// and the audio does not break. Only a change that cannot go to a live filter makes mpv build the filter chain again:
    /// the first switch on while no equalizer is in the chain, and a change when no file is loaded.
    /// The settings can be set before initialize(). A file that starts later gets the chain of the settings that were stored at that time. When these settings are
    /// older than the settings now, the player writes the new settings in the first moment of the new file.
    void setEqualizer(const EqualizerSettings &settings);
    const EqualizerSettings &equalizer() const { return m_equalizer; }

    /// Add the measurement filter of the visualiser to the audio filter chain, after the equalizer, or take it out.
    /// The filter costs CPU time, so the chain has it only while the visualiser needs it. A change makes mpv build the filter chain again.
    /// The filter is a separate entry of the chain: the equalizer keeps its live filters. The sound has the format 48 kHz and stereo
    /// while the filter is on.
    void setAnalysisEnabled(bool enabled);
    bool analysisEnabled() const { return m_analysis; }
    /// Ask mpv for the newest measurement of the filter. The answer comes with analysisReady(). A request while the last request
    /// has no answer is ignored. mpv gives no answer when the filter has not measured a block yet.
    void requestAnalysis();

    PlaybackState state() const { return m_state; }
    /// Duration of the current file in seconds, or no value when it is not known.
    std::optional<double> duration() const { return m_duration; }

    /// The stream information of the file that plays. It is empty from the call of load() or stop() until mpv knows the values of the
    /// new file. The values come after fileLoaded(), one by one.
    const StreamInfo &streamInfo() const { return m_streamInfo; }

    /// Read the audio position in seconds from mpv now. The value includes the delay of the audio driver.
    /// The function waits for mpv. No value is returned when no audio plays.
    std::optional<double> audioPts() const;
    /// Read the normal playback position in seconds from mpv now.
    std::optional<double> timePos() const;
    /// Read the playback speed from mpv now.
    std::optional<double> speed() const;
    /// Read the pitch correction from mpv now. No value when mpv does not answer.
    std::optional<bool> pitchCorrection() const;
    /// Read the volume in percent from mpv now. No value when mpv does not answer.
    std::optional<double> volume() const;
    /// Read the mute state from mpv now. No value when mpv does not answer.
    std::optional<bool> muted() const;
    /// True when a seek to @p seconds works now. A file that mpv can seek in always works. A stream without a length and without
    /// range requests (the output of a transcoder) cannot seek: mpv drops a seek to a position that it has not read yet, and it sends
    /// no event for the dropped seek. Such a stream can seek inside the part that mpv has read. The function waits for mpv.
    bool canSeekTo(double seconds) const;

Q_SIGNALS:
    void stateChanged(Araeplay::PlaybackState state);
    void durationChanged(std::optional<double> seconds);
    /// The file is ready to play. Seeking is possible.
    void fileLoaded();
    /// A seek, or a start after a load, is finished and the audio plays again from the new position.
    void playbackRestarted();
    /// A file ended. @p continues is true when mpv goes on with the next file (see setNext()) after an end
    /// with the reason EndOfFile or Error. The state is then not Stopped, and no new load is needed.
    /// @p nextId is the name that setNext() gave to the file that mpv starts. It is empty when @p continues is false.
    void fileEnded(Araeplay::MpvPlayer::EndReason reason, bool continues, const QString &nextId);
    void positionChanged(double seconds);
    /// A value of the stream information changed. The bit rate of a stream changes at most once for each second, and only
    /// when the rounded value in kbit/s changes.
    void streamInfoChanged(const Araeplay::StreamInfo &info);
    void errorOccurred(const QString &message);
    /// A change of the equalizer reached mpv. @p live is true when the live filters took it, and false when mpv built the
    /// filter chain again. A failed live change ends with a new chain, so this signal comes once for each change.
    void equalizerUpdated(bool live);
    /// The answer to requestAnalysis(): the newest levels of the measurement filter.
    void analysisReady(const Araeplay::AnalysisFrame &frame);

private:
    /// Values of reply_userdata. A reply with an error is reported to the user.
    enum : uint64_t {
        CommandReply = 1,
        /// The replies of the commands that change the playlist. Each one tells what the playlist of mpv holds now.
        LoadReply,
        StopReply,
        ClearReply,
        AppendReply,
        /// The replies of the commands that set the equalizer.
        EqualizerLiveReply,
        EqualizerChainReply,
        /// The reply of a new filter chain for the measurement filter. It tells nothing to the user of the player.
        AnalysisChainReply,
        /// The reply of the property "af-metadata/<label>".
        AnalysisReply,
        GainReply,
        /// The reply_userdata of the observed property "audio-bitrate".
        BitRateObserver,
    };

    void processEvents();
    void handleReply(const mpv_event &event);
    /// The value of the mpv option "af" for the equalizer and the measurement filter. Empty when mpv needs no filter.
    QString filterChainSpec() const;
    /// Write the filter chain as the mpv option "af". mpv builds the filter chain again. @p replyId is the reply of the command.
    void writeFilterChain(uint64_t replyId = EqualizerChainReply);
    /// Send the gain of the current file to mpv when it is not the gain that mpv has.
    void writeGain();
    /// Send the changed values of the equalizer to the filters of the chain that plays.
    void updateEqualizerLive();
    /// Read the answer of requestAnalysis().
    void handleAnalysisReply(const mpv_event &event);
    void handlePropertyChange(const mpv_event_property &property);
    void setState();
    /// Observe "audio-bitrate" from the start. The first report has the value that mpv has now.
    void observeBitRate();
    /// Read the codec, the sample rate, and the channels of the file that plays from mpv.
    void readStreamFormat();
    /// Remove all stream information and close the file for property changes until mpv starts the next file.
    void resetStreamInfo();
    /// Send streamInfoChanged() for the changed values. The bit rate waits when the last report is less than a second old.
    void publishStreamInfo();
    /// Send a command to mpv. The reply comes as an event. Return false when mpv did not take the command.
    bool sendCommand(const std::initializer_list<QByteArray> &arguments, uint64_t replyId = CommandReply);
    void setOption(const char *name, const QByteArray &value);
    std::optional<double> readDouble(const char *name) const;
    std::optional<int64_t> readInt(const char *name) const;
    static void wakeup(void *self);

    mpv_handle *m_handle = nullptr;
    std::atomic_bool m_wakeupPending = false;
    bool m_fileLoaded = false;
    bool m_loading = false;
    bool m_paused = false;
    bool m_nextRequested = false; ///< setNext() gave an address, and no later call removed it.
    /// A file after the current file, as the player knows it: the name that the user of the player gave, and the gain of the file.
    struct NextFile {
        QString id;
        double gainDb = 0.0;
    };
    std::optional<NextFile> m_nextInMpv; ///< The next file in the playlist of mpv, as the replies of mpv say.
    QList<NextFile> m_appendNames; ///< The append commands that have no reply yet.
    double m_gainDb = 0.0; ///< The gain that the current file must have.
    double m_fileGainDb = 0.0; ///< The gain that mpv has for the current file: the value that it got when the file started, or a later live value.
    EqualizerSettings m_equalizer;
    QString m_equalizerChain; ///< The entry of the equalizer in the value of "af" that mpv has. Empty when mpv has no equalizer.
    bool m_analysis = false; ///< The measurement filter must be in the chain.
    bool m_analysisInChain = false; ///< The value of "af" that mpv has includes the measurement filter.
    bool m_analysisPending = false; ///< A request of the measurement has no answer yet.
    std::array<double, EqualizerSettings::kValues> m_equalizerValues{}; ///< The values that the live filters have.
    int m_equalizerCommandsPending = 0; ///< The live commands that have no reply yet.
    bool m_equalizerCommandFailed = false;
    bool m_transition = false; ///< A file ended and mpv goes on with the next file. Its start is not a new load.
    PlaybackState m_state = PlaybackState::Stopped;
    std::optional<double> m_duration;
    StreamInfo m_streamInfo; ///< The values that the signal gave last, except the bit rate (see m_pendingBitRate).
    int m_pendingBitRate = 0; ///< The newest bit rate of mpv in bits per second. m_streamInfo has it after the next report.
    bool m_streamOpen = false; ///< mpv started the current file, so the property changes are for this file.
    QTimer m_bitRateTimer; ///< Runs for one second after a report of the bit rate.
};
} // namespace Araeplay
