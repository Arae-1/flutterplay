// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/mpvplayer.h"

#include "core/player/logredaction.h"
#include "core/queue/starttrace.h"

#include <QLoggingCategory>
#include <QMetaObject>
#include <QStringList>
#include <QVarLengthArray>

#include <mpv/client.h>

Q_LOGGING_CATEGORY(playerLog, "araeplay.player")

namespace Araeplay
{
namespace
{
MpvPlayer::EndReason toEndReason(mpv_end_file_reason reason)
{
    switch (reason) {
    case MPV_END_FILE_REASON_EOF:
        return MpvPlayer::EndReason::EndOfFile;
    case MPV_END_FILE_REASON_ERROR:
        return MpvPlayer::EndReason::Error;
    default:
        return MpvPlayer::EndReason::Stopped;
    }
}
} // namespace

MpvPlayer::MpvPlayer(QObject *parent)
    : QObject(parent)
{
    m_bitRateTimer.setSingleShot(true);
    m_bitRateTimer.setInterval(1000);
    connect(&m_bitRateTimer, &QTimer::timeout, this, &MpvPlayer::publishStreamInfo);
}

MpvPlayer::~MpvPlayer()
{
    if (m_handle) {
        // mpv calls the callback while it holds the lock "wakeup_lock" of the handle, and mpv_set_wakeup_callback() takes the same lock
        // (player/client.c). When the call returns, no thread of mpv is in the callback, and no thread calls it again. So the callback
        // cannot use this object after this point. The events that it posted before are removed by the destructor of QObject.
        mpv_set_wakeup_callback(m_handle, nullptr, nullptr);
        mpv_terminate_destroy(m_handle);
    }
}

bool MpvPlayer::initialize(const Options &options, QString *error)
{
    Q_ASSERT(!m_handle);
    m_handle = mpv_create();
    if (!m_handle) {
        if (error) {
            *error = QStringLiteral("mpv_create failed");
        }
        return false;
    }

    setOption("config", "no");
    setOption("terminal", "no");
    setOption("ytdl", "no");
    // The built-in script "auto_profiles" registers hooks. The player has no profiles, and mpv warns about the open hooks when it closes.
    setOption("load-auto-profiles", "no");
    setOption("idle", "yes");
    setOption("vid", "no");
    setOption("audio-display", "no");
    setOption("gapless-audio", "yes");
    // Open the next file of the playlist as soon as the current file is read. A stream then has no start delay.
    setOption("prefetch-playlist", "yes");
    setOption("keep-open", "no");
    setOption("audio-client-name", "araeplay");
    if (!options.audioOutput.isEmpty()) {
        setOption("ao", options.audioOutput.toUtf8());
    }
    if (!options.audioDevice.isEmpty()) {
        setOption("audio-device", options.audioDevice.toUtf8());
    }
    for (auto it = options.extraOptions.cbegin(); it != options.extraOptions.cend(); ++it) {
        setOption(it.key().toUtf8().constData(), it.value().toUtf8());
    }

    const int status = mpv_initialize(m_handle);
    if (status < 0) {
        if (error) {
            *error = QString::fromUtf8(mpv_error_string(status));
        }
        mpv_terminate_destroy(m_handle);
        m_handle = nullptr;
        return false;
    }

    mpv_request_log_messages(m_handle, "warn");
    mpv_observe_property(m_handle, 0, "pause", MPV_FORMAT_FLAG);
    mpv_observe_property(m_handle, 0, "duration", MPV_FORMAT_DOUBLE);
    mpv_observe_property(m_handle, 0, "time-pos", MPV_FORMAT_DOUBLE);
    observeBitRate();
    mpv_set_wakeup_callback(m_handle, &MpvPlayer::wakeup, this);
    if (!filterChainSpec().isEmpty()) {
        writeFilterChain();
    }
    return true;
}

namespace
{
/// The filter "amerge" of FFmpeg warns each time it joins streams that have no channel layout. The measurement filter does so by design:
/// it joins one mono stream for each band. The warning has no meaning for the user.
bool isMergeNotice(const QString &text)
{
    return text.contains(QLatin1String("Parsed_amerge")) && (text.contains(QLatin1String("No channel layout for input")) || text.contains(QLatin1String("channel layouts overlap")));
}

/// The mpv option of the gain of one file. The text has two decimals. The format "f" does not depend on the locale.
QByteArray gainOption(double gainDb)
{
    return "volume-gain=" + QByteArray::number(gainDb, 'f', 2);
}
} // namespace

void MpvPlayer::load(const QString &url, bool startPaused, double gainDb)
{
    m_nextRequested = false;
    m_transition = false;
    resetStreamInfo();
    m_gainDb = m_fileGainDb = gainDb;
    // The fourth argument is the index of the playlist entry. -1 means that mpv picks the default.
    // The fifth argument is the list of options of this file only.
    const QByteArray options = QByteArray(startPaused ? "pause=yes," : "pause=no,") + gainOption(gainDb);
    sendCommand({"loadfile", url.toUtf8(), "replace", "-1", options}, LoadReply);
}

void MpvPlayer::setGain(double db)
{
    m_gainDb = db;
    if (m_fileLoaded) {
        writeGain();
    }
}

void MpvPlayer::writeGain()
{
    if (m_gainDb == m_fileGainDb) {
        return;
    }
    m_fileGainDb = m_gainDb;
    // The property sets the option for the file that plays. mpv resets it when the file stops.
    sendCommand({"set", "file-local-options/volume-gain", QByteArray::number(m_gainDb, 'f', 2)}, GainReply);
}

void MpvPlayer::setNext(const QString &url, const QString &id, double gainDb)
{
    if (!m_nextRequested && url.isEmpty()) {
        return;
    }
    // The command keeps the file that plays now. The commands run in the order of the calls.
    sendCommand({"playlist-clear"}, ClearReply);
    m_nextRequested = !url.isEmpty();
    if (m_nextRequested) {
        m_appendNames.append({id, gainDb});
        if (!sendCommand({"loadfile", url.toUtf8(), "append", "-1", gainOption(gainDb)}, AppendReply)) {
            m_appendNames.removeLast();
            m_nextRequested = false;
        }
    }
}

void MpvPlayer::stop()
{
    m_nextRequested = false;
    m_transition = false;
    resetStreamInfo();
    sendCommand({"stop"}, StopReply);
}

void MpvPlayer::setPaused(bool paused)
{
    int flag = paused ? 1 : 0;
    mpv_set_property_async(m_handle, CommandReply, "pause", MPV_FORMAT_FLAG, &flag);
}

void MpvPlayer::seek(double seconds)
{
    sendCommand({"seek", QByteArray::number(seconds, 'f', 6), "absolute+exact"});
}

void MpvPlayer::setSpeed(double speed)
{
    mpv_set_property_async(m_handle, CommandReply, "speed", MPV_FORMAT_DOUBLE, &speed);
}

void MpvPlayer::setPitchCorrection(bool enabled)
{
    int flag = enabled ? 1 : 0;
    mpv_set_property_async(m_handle, CommandReply, "audio-pitch-correction", MPV_FORMAT_FLAG, &flag);
}

void MpvPlayer::setVolume(double percent)
{
    mpv_set_property_async(m_handle, CommandReply, "volume", MPV_FORMAT_DOUBLE, &percent);
}

void MpvPlayer::setMuted(bool muted)
{
    int flag = muted ? 1 : 0;
    mpv_set_property_async(m_handle, CommandReply, "mute", MPV_FORMAT_FLAG, &flag);
}

void MpvPlayer::setEqualizer(const EqualizerSettings &settings)
{
    m_equalizer = settings.clamped();
    if (!m_handle) {
        return; // initialize() writes the equalizer.
    }
    if (m_fileLoaded) {
        updateEqualizerLive();
    } else {
        // No chain plays. mpv can build the new chain without a break in the audio.
        writeFilterChain();
    }
}

QString MpvPlayer::filterChainSpec() const
{
    QStringList entries;
    // The equalizer comes first, so the measurement shows the sound that the equalizer made.
    if (const QString equalizer = m_equalizer.filterSpec(); !equalizer.isEmpty()) {
        entries.append(equalizer);
    }
    if (m_analysis) {
        entries.append(analysisFilterSpec());
    }
    return entries.join(QLatin1Char(','));
}

void MpvPlayer::writeFilterChain(uint64_t replyId)
{
    m_equalizerChain = m_equalizer.filterSpec();
    m_equalizerValues = m_equalizer.filterValues();
    m_analysisInChain = m_analysis;
    // The value is the new list of audio filters. An empty value removes all filters.
    sendCommand({"set", "af", filterChainSpec().toUtf8()}, replyId);
}

void MpvPlayer::setAnalysisEnabled(bool enabled)
{
    if (m_analysis == enabled) {
        return;
    }
    m_analysis = enabled;
    if (!m_handle) {
        return; // initialize() writes the chain.
    }
    writeFilterChain(AnalysisChainReply);
}

void MpvPlayer::requestAnalysis()
{
    if (!m_handle || !m_analysis || !m_analysisInChain || m_analysisPending) {
        return;
    }
    m_analysisPending = mpv_get_property_async(m_handle, AnalysisReply, analysisProperty().toUtf8().constData(), MPV_FORMAT_NODE) >= 0;
}

void MpvPlayer::updateEqualizerLive()
{
    if (m_equalizerChain.isEmpty()) {
        // mpv has no equalizer in its chain. Only a switch on needs one.
        if (m_equalizer.enabled) {
            writeFilterChain();
        }
        return;
    }
    const auto values = m_equalizer.filterValues();
    for (int index = 0; index < EqualizerSettings::kValues; ++index) {
        if (values[index] == m_equalizerValues[index]) {
            continue;
        }
        const bool isBand = index < EqualizerSettings::kBands;
        const QString target = isBand ? EqualizerSettings::bandFilterName(index) : EqualizerSettings::volumeFilterName();
        const QString value = QString::number(values[index], 'f', 2);
        // The commands of FFmpeg: "gain" of the filter "equalizer" in dB, and "volume" of the filter "volume".
        if (sendCommand({"af-command", EqualizerSettings::filterLabel().toUtf8(), isBand ? "gain" : "volume", isBand ? value.toUtf8() : (value + QStringLiteral("dB")).toUtf8(), target.toUtf8()},
                        EqualizerLiveReply)) {
            ++m_equalizerCommandsPending;
        } else {
            m_equalizerCommandFailed = true;
        }
    }
    m_equalizerValues = values;
    if (m_equalizerCommandsPending == 0 && m_equalizerCommandFailed) {
        m_equalizerCommandFailed = false;
        writeFilterChain();
    }
}

std::optional<double> MpvPlayer::appliedGain() const
{
    return readDouble("volume-gain");
}

std::optional<double> MpvPlayer::audioPts() const
{
    return readDouble("audio-pts");
}

std::optional<double> MpvPlayer::timePos() const
{
    return readDouble("time-pos");
}

std::optional<double> MpvPlayer::speed() const
{
    return readDouble("speed");
}

std::optional<bool> MpvPlayer::pitchCorrection() const
{
    int flag = 0;
    if (mpv_get_property(m_handle, "audio-pitch-correction", MPV_FORMAT_FLAG, &flag) < 0) {
        return std::nullopt;
    }
    return flag != 0;
}

std::optional<double> MpvPlayer::volume() const
{
    return readDouble("volume");
}

std::optional<bool> MpvPlayer::muted() const
{
    int flag = 0;
    if (mpv_get_property(m_handle, "mute", MPV_FORMAT_FLAG, &flag) < 0) {
        return std::nullopt;
    }
    return flag != 0;
}

bool MpvPlayer::canSeekTo(double seconds) const
{
    int seekable = 0;
    if (mpv_get_property(m_handle, "seekable", MPV_FORMAT_FLAG, &seekable) >= 0 && seekable != 0) {
        return true;
    }
    // The stream cannot seek by itself. The demuxer cache can seek inside the ranges that it holds.
    mpv_node state{};
    if (mpv_get_property(m_handle, "demuxer-cache-state", MPV_FORMAT_NODE, &state) < 0) {
        return false;
    }
    bool inRange = false;
    if (state.format == MPV_FORMAT_NODE_MAP) {
        for (int i = 0; i < state.u.list->num; ++i) {
            const mpv_node &ranges = state.u.list->values[i];
            if (QByteArrayView(state.u.list->keys[i]) != QByteArrayView("seekable-ranges") || ranges.format != MPV_FORMAT_NODE_ARRAY) {
                continue;
            }
            for (int r = 0; r < ranges.u.list->num; ++r) {
                const mpv_node &range = ranges.u.list->values[r];
                if (range.format != MPV_FORMAT_NODE_MAP) {
                    continue;
                }
                double start = 0.0;
                double end = -1.0;
                for (int k = 0; k < range.u.list->num; ++k) {
                    const mpv_node &value = range.u.list->values[k];
                    if (value.format != MPV_FORMAT_DOUBLE) {
                        continue;
                    }
                    if (QByteArrayView(range.u.list->keys[k]) == QByteArrayView("start")) {
                        start = value.u.double_;
                    } else if (QByteArrayView(range.u.list->keys[k]) == QByteArrayView("end")) {
                        end = value.u.double_;
                    }
                }
                inRange = inRange || (seconds >= start && seconds <= end);
            }
        }
    }
    mpv_free_node_contents(&state);
    return inRange;
}

std::optional<int64_t> MpvPlayer::readInt(const char *name) const
{
    int64_t value = 0;
    if (mpv_get_property(m_handle, name, MPV_FORMAT_INT64, &value) < 0) {
        return std::nullopt;
    }
    return value;
}

std::optional<double> MpvPlayer::readDouble(const char *name) const
{
    double value = 0;
    if (mpv_get_property(m_handle, name, MPV_FORMAT_DOUBLE, &value) < 0) {
        return std::nullopt;
    }
    return value;
}

void MpvPlayer::setOption(const char *name, const QByteArray &value)
{
    const int status = mpv_set_option_string(m_handle, name, value.constData());
    if (status < 0) {
        qCWarning(playerLog) << "Cannot set mpv option" << name << ":" << mpv_error_string(status);
    }
}

bool MpvPlayer::sendCommand(const std::initializer_list<QByteArray> &arguments, uint64_t replyId)
{
    QVarLengthArray<const char *, 8> argv;
    for (const QByteArray &argument : arguments) {
        argv.append(argument.constData());
    }
    argv.append(nullptr);
    const int status = mpv_command_async(m_handle, replyId, argv.data());
    if (status < 0) {
        Q_EMIT errorOccurred(QString::fromUtf8(mpv_error_string(status)));
    }
    return status >= 0;
}

void MpvPlayer::wakeup(void *self)
{
    // This function runs in a thread of mpv. It only posts one event to the thread of the player.
    auto *player = static_cast<MpvPlayer *>(self);
    if (!player->m_wakeupPending.exchange(true)) {
        QMetaObject::invokeMethod(player, &MpvPlayer::processEvents, Qt::QueuedConnection);
    }
}

void MpvPlayer::processEvents()
{
    // Clear the flag first. A wakeup during the loop then posts a new call.
    m_wakeupPending = false;
    while (m_handle) {
        const mpv_event *event = mpv_wait_event(m_handle, 0);
        if (event->event_id == MPV_EVENT_NONE) {
            return;
        }
        switch (event->event_id) {
        case MPV_EVENT_START_FILE:
            StartTrace::step(StartTrace::Step::MpvStartFile);
            m_streamOpen = true;
            // A new observation reports the bit rate of the new file also when it is the same as the bit rate of the file before.
            observeBitRate();
            if (!m_transition) {
                m_loading = true;
                m_fileLoaded = false;
                setState();
            }
            m_transition = false;
            break;
        case MPV_EVENT_FILE_LOADED:
            StartTrace::step(StartTrace::Step::MpvFileLoaded);
            m_loading = false;
            m_fileLoaded = true;
            setState();
            writeGain(); // The gain may have changed while the file loaded.
            // The chain of this file came from the value of "af" that mpv had when the file started.
            if (m_equalizerChain != m_equalizer.filterSpec()) {
                writeFilterChain();
            } else if (m_analysisInChain != m_analysis) {
                writeFilterChain(AnalysisChainReply);
            }
            Q_EMIT fileLoaded();
            break;
        case MPV_EVENT_END_FILE: {
            const auto *end = static_cast<const mpv_event_end_file *>(event->data);
            if (end->reason == MPV_END_FILE_REASON_REDIRECT) {
                break;
            }
            resetStreamInfo();
            // mpv chose the next file when it sent this event. The replies before this event show the playlist at that time.
            const bool continues = m_nextInMpv && (end->reason == MPV_END_FILE_REASON_EOF || end->reason == MPV_END_FILE_REASON_ERROR);
            QString nextId;
            if (continues) {
                // mpv starts the next file now. The state stays as it is, so that no stop shows between the songs.
                nextId = m_nextInMpv->id;
                m_gainDb = m_fileGainDb = m_nextInMpv->gainDb; // mpv sets the options of the next file when it starts it.
                m_nextInMpv.reset();
                m_nextRequested = false;
                m_transition = true;
            } else {
                m_loading = false;
                m_fileLoaded = false;
                setState();
            }
            if (end->reason == MPV_END_FILE_REASON_ERROR) {
                Q_EMIT errorOccurred(QString::fromUtf8(mpv_error_string(end->error)));
            }
            Q_EMIT fileEnded(toEndReason(end->reason), continues, nextId);
            break;
        }
        case MPV_EVENT_PLAYBACK_RESTART:
            StartTrace::step(StartTrace::Step::FirstAudio, QStringLiteral("playback-restart"));
            readStreamFormat();
            Q_EMIT playbackRestarted();
            break;
        case MPV_EVENT_PROPERTY_CHANGE:
            handlePropertyChange(*static_cast<const mpv_event_property *>(event->data));
            break;
        case MPV_EVENT_COMMAND_REPLY:
        case MPV_EVENT_SET_PROPERTY_REPLY:
            handleReply(*event);
            break;
        case MPV_EVENT_GET_PROPERTY_REPLY:
            handleAnalysisReply(*event);
            break;
        case MPV_EVENT_LOG_MESSAGE: {
            const auto *message = static_cast<const mpv_event_log_message *>(event->data);
            if (isMergeNotice(QString::fromUtf8(message->text))) {
                break;
            }
            // The text can hold a stream address with the login token.
            qCWarning(playerLog).noquote() << message->prefix << redactUrlQueries(QString::fromUtf8(message->text));
            break;
        }
        default:
            break;
        }
    }
}

void MpvPlayer::handleReply(const mpv_event &event)
{
    switch (event.reply_userdata) {
    case LoadReply:
    case StopReply:
    case ClearReply:
        m_nextInMpv.reset();
        break;
    case EqualizerLiveReply:
        // A live filter that does not exist or does not take the value makes the chain wrong. Build it again.
        m_equalizerCommandFailed = m_equalizerCommandFailed || event.error < 0;
        if (--m_equalizerCommandsPending == 0) {
            if (m_equalizerCommandFailed) {
                m_equalizerCommandFailed = false;
                writeFilterChain();
            } else {
                Q_EMIT equalizerUpdated(true);
            }
        }
        return; // A failed live command is not an error for the user. The chain is built again.
    case EqualizerChainReply:
        Q_EMIT equalizerUpdated(false);
        break;
    case GainReply:
        if (event.error < 0) {
            // The file ended in the moment of the command. The gain of the next file comes with that file.
            qCWarning(playerLog) << "Cannot set the gain of the file:" << mpv_error_string(event.error);
        }
        return;
    case AppendReply: {
        const NextFile file = m_appendNames.takeFirst();
        if (event.error >= 0) {
            m_nextInMpv = file;
        }
        break;
    }
    default:
        break;
    }
    if (event.error < 0) {
        Q_EMIT errorOccurred(QString::fromUtf8(mpv_error_string(event.error)));
    }
}

void MpvPlayer::handleAnalysisReply(const mpv_event &event)
{
    if (event.reply_userdata != AnalysisReply) {
        return;
    }
    m_analysisPending = false;
    const auto *property = static_cast<const mpv_event_property *>(event.data);
    // An error means that the filter has no metadata yet: the file has not started, or the chain is new.
    if (event.error < 0 || !property || property->format != MPV_FORMAT_NODE) {
        return;
    }
    const auto *node = static_cast<const mpv_node *>(property->data);
    if (node->format != MPV_FORMAT_NODE_MAP) {
        return;
    }
    AnalysisMetadata metadata;
    for (int index = 0; index < node->u.list->num; ++index) {
        const mpv_node &value = node->u.list->values[index];
        if (value.format == MPV_FORMAT_STRING) {
            metadata.insert(QString::fromUtf8(node->u.list->keys[index]), QString::fromUtf8(value.u.string));
        }
    }
    if (const auto frame = parseAnalysis(metadata)) {
        Q_EMIT analysisReady(*frame);
    }
}

void MpvPlayer::handlePropertyChange(const mpv_event_property &property)
{
    const QByteArray name = property.name;
    if (name == "pause" && property.format == MPV_FORMAT_FLAG) {
        m_paused = *static_cast<const int *>(property.data) != 0;
        setState();
    } else if (name == "duration") {
        m_duration = property.format == MPV_FORMAT_DOUBLE ? std::optional(*static_cast<const double *>(property.data))
                                                          : std::nullopt;
        Q_EMIT durationChanged(m_duration);
    } else if (name == "time-pos" && property.format == MPV_FORMAT_DOUBLE) {
        Q_EMIT positionChanged(*static_cast<const double *>(property.data));
    } else if (name == "audio-bitrate" && m_streamOpen) {
        m_pendingBitRate = property.format == MPV_FORMAT_DOUBLE ? static_cast<int>(*static_cast<const double *>(property.data)) : 0;
        publishStreamInfo();
    }
}

void MpvPlayer::observeBitRate()
{
    mpv_unobserve_property(m_handle, BitRateObserver);
    mpv_observe_property(m_handle, BitRateObserver, "audio-bitrate", MPV_FORMAT_DOUBLE);
}

void MpvPlayer::readStreamFormat()
{
    if (!m_streamOpen) {
        return;
    }
    // mpv reports a change of the decoder values only when they differ from the values that it reported last, and it keeps the old
    // values until the decoder of the new file starts. So an observer can miss the values of a file with the same format as
    // the file before. At the restart the decoder runs, and a read gives the values of this file.
    char *codec = mpv_get_property_string(m_handle, "audio-codec-name");
    m_streamInfo.codec = codec ? QString::fromUtf8(codec) : QString();
    mpv_free(codec);
    m_streamInfo.sampleRate = static_cast<int>(readInt("audio-params/samplerate").value_or(0));
    m_streamInfo.channels = static_cast<int>(readInt("audio-params/channel-count").value_or(0));
    publishStreamInfo();
}

void MpvPlayer::resetStreamInfo()
{
    m_streamOpen = false;
    m_pendingBitRate = 0;
    m_bitRateTimer.stop();
    if (!m_streamInfo.isEmpty()) {
        m_streamInfo = {};
        Q_EMIT streamInfoChanged(m_streamInfo);
    }
}

void MpvPlayer::publishStreamInfo()
{
    StreamInfo info = m_streamInfo;
    StreamInfo pending;
    pending.bitRate = m_pendingBitRate;
    // A bit rate with a new rounded value is reported at once, when the last report is more than a second old.
    // Else the timer calls this function again later.
    if (pending.bitRateKbps() != m_streamInfo.bitRateKbps() && !m_bitRateTimer.isActive()) {
        info.bitRate = m_pendingBitRate;
        m_bitRateTimer.start();
    }
    if (info != m_streamInfo) {
        m_streamInfo = info;
        Q_EMIT streamInfoChanged(m_streamInfo);
    }
}

void MpvPlayer::setState()
{
    const PlaybackState state = derivePlaybackState(m_fileLoaded, m_loading, m_paused);
    if (state != m_state) {
        m_state = state;
        Q_EMIT stateChanged(state);
    }
}
} // namespace Araeplay
