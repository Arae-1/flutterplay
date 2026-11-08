// SPDX-License-Identifier: GPL-3.0-or-later
//
// araeplay-grouptest: run ONE role of a group in this process, on the real network.
// The host and the members run in separate processes, for example in separate containers.
// The tool uses the real group code (transport, crypto, session, sync) and the mpv audio output "null".
// The audio comes from the stream endpoint of the fake server (araeplay-fakeserver --stream-seconds N).
//
// Log lines (one per line, to stdout or to the file of --log):
//   T <ns> <role> audio-pts <seconds>   <ns> is CLOCK_REALTIME in nanoseconds, taken right after the player was read.
//   T <ns> <role> event <text>          an event of the role.
//   T <ns> <role> trace <text>          with --trace: a line of the sync trace. The times in the text are on the sync clock
//                                       (CLOCK_MONOTONIC_RAW), which the containers of one kernel share.
// The host also prints "JOIN key=<key> address=<address>:<port>" when it listens.
// Exit codes: 0 ok, 2 wrong arguments, 3 the join failed or the group did not form, 4 the connection was lost.

#include "core/api/subsonicauth.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "group/groupplayback.h"

#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFile>
#include <QLoggingCategory>
#include <QHostAddress>
#include <QMetaEnum>
#include <QNetworkInterface>
#include <QTextStream>
#include <QTimer>
#include <QUrl>
#include <QUrlQuery>

#include <chrono>
#include <clocale>
#include <ctime>
#include <memory>

using namespace Araeplay;

namespace
{
constexpr int exitUsage = 2;
constexpr int exitJoinFailed = 3;
constexpr int exitConnectionLost = 4;

/// The user name and the password of araeplay-fakeserver.
const QString fakeUser = QStringLiteral("ann");
const QString fakePassword = QStringLiteral("correct horse");
const QString songId = QStringLiteral("s0-0-0");

struct Step {
    int seconds = 0;
    qint64 seekMs = 0;
};

qint64 wallClockNs()
{
    timespec now{};
    clock_gettime(CLOCK_REALTIME, &now);
    return qint64(now.tv_sec) * 1'000'000'000 + now.tv_nsec;
}

QString reasonText(GroupGuestTransport::Error reason)
{
    return QString::fromLatin1(QMetaEnum::fromType<GroupGuestTransport::Error>().valueToKey(int(reason)));
}

QString stateText(PlaybackState state)
{
    switch (state) {
    case PlaybackState::Stopped:
        return QStringLiteral("stopped");
    case PlaybackState::Loading:
        return QStringLiteral("loading");
    case PlaybackState::Playing:
        return QStringLiteral("playing");
    case PlaybackState::Paused:
        return QStringLiteral("paused");
    }
    return QString();
}

/// The first IPv4 address of this machine that is not a loopback address. Without one, the loopback address.
QString defaultAddress()
{
    for (const QHostAddress &address : QNetworkInterface::allAddresses()) {
        if (address.protocol() == QAbstractSocket::IPv4Protocol && !address.isLoopback()) {
            return address.toString();
        }
    }
    return QStringLiteral("127.0.0.1");
}

class GroupTest;
GroupTest *traceTarget = nullptr;

class GroupTest : public QObject
{
    Q_OBJECT

public:
    struct Settings {
        bool isHost = false;
        QString serverUrl;
        QString name;
        QString address; ///< member: the address of the host. Host: the address that the join line shows.
        quint16 port = 0;
        QString key;
        int durationSeconds = 30;
        int waitMembers = 1;
        int queuedBefore = 0; ///< host: songs that are in the queue, and playing, before the first member joins.
        int sampleMs = 250;
        int timeoutSeconds = 60; ///< host: wait for the members. Member: wait for the join.
        int maxSeconds = 300; ///< a member stops after this time even when the host does not end the group
        QList<Step> seeks;
        QList<int> pauses;
        QList<int> resumes;
        QString logPath;
        bool trace = false;
        int maxBitRate = 0; ///< kbps. Above 0: the stream address has maxBitRate, and a seek that the player cannot do loads a stream with timeOffset.
    };

    explicit GroupTest(const Settings &settings)
        : m_settings(settings)
        , m_role(settings.isHost ? QStringLiteral("host") : QStringLiteral("member"))
    {
    }

    bool setup()
    {
        if (!m_settings.logPath.isEmpty()) {
            m_logFile.setFileName(m_settings.logPath);
            if (!m_logFile.open(QIODevice::WriteOnly | QIODevice::Text)) {
                qCritical().noquote() << "Cannot write" << m_settings.logPath << ":" << m_logFile.errorString();
                return false;
            }
        }
        if (m_settings.trace) {
            traceTarget = this;
            QLoggingCategory::setFilterRules(QStringLiteral("araeplay.group.sync.debug=true"));
            qInstallMessageHandler([](QtMsgType, const QMessageLogContext &context, const QString &message) {
                if (traceTarget && QLatin1String(context.category) == QLatin1String("araeplay.group.sync")) {
                    traceTarget->trace(message);
                }
            });
        }
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!m_player.initialize(options, &error)) {
            qCritical().noquote() << "Cannot start the player:" << error;
            return false;
        }
        m_controller = std::make_unique<PlaybackController>(&m_player, &m_queue);
        m_controller->setStreamUrlProvider([this](const Song &song) { return streamUrl(song.id); });
        m_controller->setSeekUrlProvider([this](const Song &song, int offsetSeconds) {
            return m_settings.maxBitRate > 0 ? streamUrl(song.id, offsetSeconds) : QString();
        });

        GroupPlayback::Config config;
        config.songResolver = [](const SongInfo &info) {
            Song song;
            song.id = info.songId;
            song.title = info.title;
            song.artistName = info.artist;
            song.albumName = info.album;
            song.durationMs = 3'600'000;
            return song;
        };
        m_group = std::make_unique<GroupPlayback>(*m_controller, config);

        connect(&m_player, &MpvPlayer::stateChanged, this, [this](PlaybackState state) { event(QStringLiteral("state ") + stateText(state)); });
        connect(m_group.get(), &GroupPlayback::memberJoined, this, [this](const QString &name) { event(QStringLiteral("member-joined ") + name); });
        connect(m_group.get(), &GroupPlayback::memberLeft, this, [this](const QString &name) { event(QStringLiteral("member-left ") + name); });
        connect(m_group.get(), &GroupPlayback::songSkippedLocally, this, [this](const QString &id, const QString &, const QString &reason) {
            event(QStringLiteral("error song-skipped %1 %2").arg(id, reason));
        });
        connect(m_group.get(), &GroupPlayback::commandRefused, this, [this](CommandResult result, const QString &) {
            event(QStringLiteral("error command-refused %1").arg(int(result)));
        });
        return true;
    }

    void run()
    {
        m_sampler.setTimerType(Qt::PreciseTimer);
        connect(&m_sampler, &QTimer::timeout, this, &GroupTest::sample);
        m_sampler.start(m_settings.sampleMs);
        if (m_settings.isHost) {
            runHost();
        } else {
            runMember();
        }
    }

private:
    QString streamUrl(const QString &id, int offsetSeconds = 0) const
    {
        const QString salt = SubsonicAuth::makeSalt();
        QUrl url(m_settings.serverUrl + QStringLiteral("/rest/stream"));
        QUrlQuery query;
        query.addQueryItem(QStringLiteral("id"), id);
        if (m_settings.maxBitRate > 0) {
            query.addQueryItem(QStringLiteral("maxBitRate"), QString::number(m_settings.maxBitRate));
        }
        if (offsetSeconds > 0) {
            query.addQueryItem(QStringLiteral("timeOffset"), QString::number(offsetSeconds));
        }
        query.addQueryItem(QStringLiteral("u"), fakeUser);
        query.addQueryItem(QStringLiteral("s"), salt);
        query.addQueryItem(QStringLiteral("t"), SubsonicAuth::makeToken(fakePassword, salt));
        query.addQueryItem(QStringLiteral("v"), QStringLiteral("1.16.1"));
        query.addQueryItem(QStringLiteral("c"), QStringLiteral("araeplay-grouptest"));
        url.setQuery(query);
        return url.toString();
    }

    void write(const QString &line)
    {
        if (m_logFile.isOpen()) {
            m_logFile.write(line.toUtf8() + '\n');
            m_logFile.flush();
        } else {
            QTextStream(stdout) << line << Qt::endl;
        }
    }

    void event(const QString &text)
    {
        write(QStringLiteral("T %1 %2 event %3").arg(wallClockNs()).arg(m_role, text));
    }

public:
    void trace(const QString &text)
    {
        write(QStringLiteral("T %1 %2 trace %3").arg(wallClockNs()).arg(m_role, text));
    }

private:

    void sample()
    {
        const std::optional<double> pts = m_controller->audioPts(); // the position in the song, also for a stream with an offset
        const qint64 at = wallClockNs();
        if (pts) {
            write(QStringLiteral("T %1 %2 audio-pts %3").arg(at).arg(m_role, QString::number(*pts, 'f', 6)));
        }
    }

    void finish(int code)
    {
        if (m_finished) {
            return;
        }
        m_finished = true;
        event(QStringLiteral("exit %1").arg(code));
        m_group->leave();
        // A short pause lets the leave message reach the other side.
        QTimer::singleShot(500, this, [code] { QCoreApplication::exit(code); });
    }

    void runHost()
    {
        if (!m_group->host(m_settings.name, m_settings.name, GroupMode::Equal, m_settings.port)) {
            qCritical() << "Cannot listen on the port" << m_settings.port;
            QCoreApplication::exit(exitJoinFailed);
            return;
        }
        const QString address = m_settings.address.isEmpty() ? defaultAddress() : m_settings.address;
        QTextStream(stdout) << "JOIN key=" << m_group->joinKey() << " address=" << address << ':' << m_group->port() << Qt::endl;
        event(QStringLiteral("listening port %1").arg(m_group->port()));

        if (m_settings.queuedBefore > 0) {
            addSongs(m_settings.queuedBefore);
            m_group->play();
        }
        auto *wait = new QTimer(this);
        connect(wait, &QTimer::timeout, this, [this, wait] {
            if (int(m_group->state().members.size()) > m_settings.waitMembers) {
                wait->stop();
                startScript();
            }
        });
        wait->start(100);
        QTimer::singleShot(m_settings.timeoutSeconds * 1000, this, [this, wait] {
            if (wait->isActive()) {
                wait->stop();
                event(QStringLiteral("error members-missing"));
                finish(exitJoinFailed);
            }
        });
    }

    void startScript()
    {
        event(QStringLiteral("script-start"));
        if (m_settings.queuedBefore == 0) {
            addSongs(1);
            m_group->play();
        }

        for (const Step &step : std::as_const(m_settings.seeks)) {
            schedule(step.seconds, [this, step] {
                event(QStringLiteral("action seek %1").arg(step.seekMs));
                m_group->seek(step.seekMs);
            });
        }
        for (int seconds : std::as_const(m_settings.pauses)) {
            schedule(seconds, [this] {
                event(QStringLiteral("action pause"));
                m_group->pause();
            });
        }
        for (int seconds : std::as_const(m_settings.resumes)) {
            schedule(seconds, [this] {
                event(QStringLiteral("action resume"));
                m_group->play();
            });
        }
        schedule(m_settings.durationSeconds, [this] { finish(0); });
    }

    /// Add songs with the same stream, long and non-ASCII texts, and a length in the group item.
    void addSongs(int count)
    {
        for (int index = 0; index < count; ++index) {
            Song song;
            song.id = index == 0 ? songId : QStringLiteral("s0-0-%1").arg(index);
            song.title = QStringLiteral("Test tone %1 \u00e5\u00df\u4e2d\u6587 \U0001F3B5").arg(index);
            song.artistName = QStringLiteral("grouptest");
            song.albumName = index % 2 == 0 ? QStringLiteral("grouptest") : QString();
            song.durationMs = 3'600'000 + index * 1'000;
            m_group->add(song);
        }
    }

    template<typename Function>
    void schedule(int seconds, Function function)
    {
        QTimer::singleShot(std::chrono::seconds(seconds), Qt::PreciseTimer, this, function);
    }

    void runMember()
    {
        connect(m_group.get(), &GroupPlayback::inGroupChanged, this, [this] {
            if (m_group->inGroup()) {
                event(QStringLiteral("joined"));
            }
        });
        connect(m_group.get(), &GroupPlayback::joinFailed, this, [this](GroupGuestTransport::Error reason) {
            event(QStringLiteral("error join-failed %1").arg(reasonText(reason)));
            finish(exitJoinFailed);
        });
        connect(m_group.get(), &GroupPlayback::sessionEnded, this, [this](GroupGuestTransport::Error reason) {
            event(QStringLiteral("session-ended %1").arg(reasonText(reason)));
            finish(reason == GroupGuestTransport::Error::SessionEnded ? 0 : exitConnectionLost);
        });
        event(QStringLiteral("joining %1:%2").arg(m_settings.address).arg(m_settings.port));
        m_group->join(m_settings.address, m_settings.port, m_settings.key, m_settings.name);
        QTimer::singleShot(m_settings.timeoutSeconds * 1000, this, [this] {
            if (!m_group->inGroup()) {
                event(QStringLiteral("error join-timeout"));
                finish(exitJoinFailed);
            }
        });
        QTimer::singleShot(m_settings.maxSeconds * 1000, this, [this] { finish(0); });
    }

    Settings m_settings;
    QString m_role;
    QFile m_logFile;
    MpvPlayer m_player;
    PlayQueueModel m_queue;
    std::unique_ptr<PlaybackController> m_controller;
    std::unique_ptr<GroupPlayback> m_group;
    QTimer m_sampler;
    bool m_finished = false;
};

/// Read "SECONDS:POSITION" with both values in seconds.
bool parseSeek(const QString &text, Step &step)
{
    const QStringList parts = text.split(QLatin1Char(':'));
    bool okTime = false;
    bool okPosition = false;
    if (parts.size() != 2) {
        return false;
    }
    step.seconds = parts[0].toInt(&okTime);
    step.seekMs = qint64(parts[1].toDouble(&okPosition) * 1000);
    return okTime && okPosition && step.seconds >= 0 && step.seekMs >= 0;
}
} // namespace

int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);
    // mpv needs the numeric locale "C".
    std::setlocale(LC_NUMERIC, "C");
    qRegisterMetaType<Araeplay::CommandResult>();
    qRegisterMetaType<Araeplay::Notice>();
    qRegisterMetaType<Araeplay::GroupGuestTransport::Error>();

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Run one role of a group on the real network and log the audio position.\n"
                                                    "Usage: araeplay-grouptest host|member [options]"));
    parser.addHelpOption();
    parser.addPositionalArgument(QStringLiteral("mode"), QStringLiteral("host or member."));
    const auto addValue = [&parser](const QString &name, const QString &description, const QString &value = QString()) {
        parser.addOption({name, description, name, value});
    };
    addValue(QStringLiteral("server"), QStringLiteral("Base address of araeplay-fakeserver (with --stream-seconds)."));
    addValue(QStringLiteral("name"), QStringLiteral("Name of the host or the member."));
    addValue(QStringLiteral("port"), QStringLiteral("Host: port to listen on. 0 selects a free port."), QStringLiteral("0"));
    addValue(QStringLiteral("advertise"), QStringLiteral("Host: address in the JOIN line. The default is the first non-loopback IPv4 address."));
    addValue(QStringLiteral("address"), QStringLiteral("Member: HOST:PORT of the host."));
    addValue(QStringLiteral("key"), QStringLiteral("Member: join key of the host."));
    addValue(QStringLiteral("duration"), QStringLiteral("Host: seconds of playback before the group ends."), QStringLiteral("30"));
    addValue(QStringLiteral("wait-members"), QStringLiteral("Host: members to wait for before the playback starts."), QStringLiteral("1"));
    addValue(QStringLiteral("queue"), QStringLiteral("Host: songs in the queue, and playing, before the first member joins."), QStringLiteral("0"));
    addValue(QStringLiteral("seek-at"), QStringLiteral("Host: SECONDS:POSITION. Seek at that time to that position (both in seconds). Can repeat."));
    addValue(QStringLiteral("pause-at"), QStringLiteral("Host: pause at this second. Can repeat."));
    addValue(QStringLiteral("resume-at"), QStringLiteral("Host: resume at this second. Can repeat."));
    addValue(QStringLiteral("interval"), QStringLiteral("Milliseconds between two audio-pts lines."), QStringLiteral("250"));
    addValue(QStringLiteral("timeout"), QStringLiteral("Seconds to wait for the join or for the members."), QStringLiteral("60"));
    addValue(QStringLiteral("max-seconds"), QStringLiteral("Member: stop after this time at the latest."), QStringLiteral("300"));
    addValue(QStringLiteral("max-bitrate"), QStringLiteral("Max. stream bit rate in kbps, like the setting of the app. With a server that transcodes (--stream-unsized), a member loads a stream with timeOffset when it cannot seek."), QStringLiteral("0"));
    parser.addOption({QStringLiteral("trace"), QStringLiteral("Write the sync trace (ping, pong, state) to the log.")});
    addValue(QStringLiteral("log"), QStringLiteral("Write the log lines to this file instead of stdout."));
    parser.process(app);

    const QStringList positional = parser.positionalArguments();
    if (positional.size() != 1 || (positional[0] != QLatin1String("host") && positional[0] != QLatin1String("member"))) {
        qCritical() << "The mode must be host or member.";
        return exitUsage;
    }
    GroupTest::Settings settings;
    settings.isHost = positional[0] == QLatin1String("host");
    settings.serverUrl = parser.value(QStringLiteral("server"));
    settings.name = parser.value(QStringLiteral("name"));
    if (settings.name.isEmpty()) {
        settings.name = settings.isHost ? QStringLiteral("Host") : QStringLiteral("Member");
    }
    settings.trace = parser.isSet(QStringLiteral("trace"));
    settings.logPath = parser.value(QStringLiteral("log"));
    settings.durationSeconds = parser.value(QStringLiteral("duration")).toInt();
    settings.waitMembers = parser.value(QStringLiteral("wait-members")).toInt();
    settings.queuedBefore = parser.value(QStringLiteral("queue")).toInt();
    settings.sampleMs = parser.value(QStringLiteral("interval")).toInt();
    settings.timeoutSeconds = parser.value(QStringLiteral("timeout")).toInt();
    settings.maxSeconds = parser.value(QStringLiteral("max-seconds")).toInt();
    settings.port = parser.value(QStringLiteral("port")).toUShort();
    settings.maxBitRate = parser.value(QStringLiteral("max-bitrate")).toInt();
    settings.address = parser.value(QStringLiteral("advertise"));
    if (settings.serverUrl.isEmpty() || settings.sampleMs < 10) {
        qCritical() << "The option --server is required, and --interval must be 10 or more.";
        return exitUsage;
    }
    if (settings.isHost) {
        for (const QString &text : parser.values(QStringLiteral("seek-at"))) {
            Step step;
            if (!parseSeek(text, step)) {
                qCritical().noquote() << "Wrong value for --seek-at:" << text;
                return exitUsage;
            }
            settings.seeks.append(step);
        }
        for (const QString &text : parser.values(QStringLiteral("pause-at"))) {
            settings.pauses.append(text.toInt());
        }
        for (const QString &text : parser.values(QStringLiteral("resume-at"))) {
            settings.resumes.append(text.toInt());
        }
    } else {
        const QString target = parser.value(QStringLiteral("address"));
        const qsizetype colon = target.lastIndexOf(QLatin1Char(':'));
        settings.key = parser.value(QStringLiteral("key"));
        settings.address = target.left(colon);
        settings.port = colon > 0 ? target.mid(colon + 1).toUShort() : 0;
        if (settings.address.isEmpty() || settings.port == 0 || settings.key.isEmpty()) {
            qCritical() << "A member needs --address HOST:PORT and --key.";
            return exitUsage;
        }
    }

    GroupTest test(settings);
    if (!test.setup()) {
        return exitJoinFailed;
    }
    QTimer::singleShot(0, &test, [&test] { test.run(); });
    return app.exec();
}

#include "grouptest.moc"
