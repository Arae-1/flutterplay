// SPDX-License-Identifier: GPL-3.0-or-later
//
// araeplay-synctest: run one host and several guests in one process, on a simulated network.
// Each instance has its own mpv core with the audio output "null" (or another output) and its own clock.
// The tool prints how far each guest is from the host. The messages do not use the real network.

#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "group/clock.h"
#include "group/mpvsyncplayer.h"
#include "group/simulatedlink.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/syncmath.h"

#include <QCommandLineParser>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QFile>
#include <QTemporaryDir>
#include <QTextStream>
#include <QTimer>

#include <algorithm>
#include <clocale>
#include <cmath>
#include <memory>
#include <vector>

using namespace Araeplay;

namespace
{
struct Settings {
    int guests = 2;
    double delayMs = 20;
    double jitterMs = 5;
    double asymmetryMs = 0;
    double driftPpm = 0;
    int durationSeconds = 30;
    int warmupSeconds = 8;
    int leadMs = 1500;
    int lateJoinSeconds = 0;
    quint64 seed = 1;
    QString audioOutput = QStringLiteral("null");
    QString csvPath;
};

QString fixed2(double value)
{
    return QString::number(value, 'f', 2);
}

/// One simulated device: a clock, a player, and the two directions of its link to the host.
struct Device {
    std::unique_ptr<SkewedClock> clock;
    std::unique_ptr<MpvPlayer> player;
    std::unique_ptr<MpvSyncPlayer> syncPlayer;
    std::unique_ptr<SyncGuest> guest;
    std::unique_ptr<SimulatedLink> link;
    bool joined = false;
    std::vector<double> errorsMs; ///< offset to the host after the warm-up
};

class SyncTest : public QObject
{
    Q_OBJECT

public:
    SyncTest(const Settings &settings, const QString &trackPath)
        : m_settings(settings)
        , m_trackPath(trackPath)
    {
    }

    bool setup()
    {
        MpvPlayer::Options options;
        options.audioOutput = m_settings.audioOutput;
        QString error;

        m_hostPlayer = std::make_unique<MpvPlayer>();
        if (!m_hostPlayer->initialize(options, &error)) {
            qCritical().noquote() << "Cannot start the host player:" << error;
            return false;
        }
        m_hostSyncPlayer = std::make_unique<MpvSyncPlayer>(*m_hostPlayer);
        m_host = std::make_unique<SyncHost>(m_systemClock, *m_hostSyncPlayer, SyncHost::Config{}, this);

        for (int i = 0; i < m_settings.guests; ++i) {
            auto device = std::make_unique<Device>();
            // Each device has its own start time and its own rate error, as a real device has.
            const qint64 startOffsetNs = (qint64(i) + 1) * 37'000'000'000 + 123'456'789;
            const double drift = m_settings.driftPpm * (i % 2 == 0 ? 1.0 : -1.0);
            device->clock = std::make_unique<SkewedClock>(m_systemClock, startOffsetNs, drift);
            device->player = std::make_unique<MpvPlayer>();
            if (!device->player->initialize(options, &error)) {
                qCritical().noquote() << "Cannot start a guest player:" << error;
                return false;
            }
            device->syncPlayer = std::make_unique<MpvSyncPlayer>(*device->player);
            device->guest = std::make_unique<SyncGuest>(*device->clock, *device->syncPlayer, SyncGuest::Config{}, this);
            device->guest->setUrlResolver([this](const QString &) { return m_trackPath; });

            const qint64 delayNs = qint64(m_settings.delayMs * 1e6);
            const qint64 jitterNs = qint64(m_settings.jitterMs * 1e6);
            const qint64 asymmetryNs = qint64(m_settings.asymmetryMs * 1e6);
            const quint64 seed = m_settings.seed + 2 * quint64(i);
            device->link = std::make_unique<SimulatedLink>(
                m_systemClock, *m_host, *device->guest, DelayModel::Config{delayNs, jitterNs, seed},
                DelayModel::Config{delayNs + asymmetryNs, jitterNs, seed + 1}, this);
            m_devices.push_back(std::move(device));
        }
        return true;
    }

    void run()
    {
        m_wall.start();
        connect(m_host.get(), &SyncHost::stateChanged, this, [this](const StateMessage &state) {
            for (auto &device : m_devices) {
                if (device->joined) {
                    device->link->sendState(state);
                }
            }
        });

        const int lastIndex = m_settings.guests - 1;
        for (int i = 0; i < m_settings.guests; ++i) {
            const bool late = m_settings.lateJoinSeconds > 0 && i == lastIndex;
            QTimer::singleShot(late ? m_settings.lateJoinSeconds * 1000 : 0, this, [this, i] { join(*m_devices[i]); });
        }

        m_host->startTrack(QStringLiteral("track"), m_trackPath, qint64(m_settings.leadMs) * 1'000'000);

        auto *sampler = new QTimer(this);
        sampler->setTimerType(Qt::PreciseTimer);
        connect(sampler, &QTimer::timeout, this, &SyncTest::sample);
        sampler->start(250);
        QTimer::singleShot(m_settings.durationSeconds * 1000, this, &SyncTest::finish);
    }

private:
    void join(Device &device)
    {
        device.joined = true;
        device.guest->start();
        device.link->sendState(m_host->currentState());
    }

    std::optional<PositionReading> read(const MpvPlayer &player) const
    {
        const std::optional<double> pts = player.audioPts();
        const qint64 at = m_systemClock.nowNs();
        const std::optional<double> speed = player.speed();
        if (!pts || !speed) {
            return std::nullopt;
        }
        return PositionReading{qint64(*pts * 1e9), at, *speed};
    }

    void sample()
    {
        const auto reference = read(*m_hostPlayer);
        if (!reference || reference->positionNs <= 0) {
            return;
        }
        const double seconds = double(m_wall.nsecsElapsed()) / 1e9;
        const bool warm = seconds >= m_settings.warmupSeconds;

        QString line = QStringLiteral("t=%1s").arg(seconds, 6, 'f', 1);
        QString csv = QString::number(seconds, 'f', 3);
        for (std::size_t i = 0; i < m_devices.size(); ++i) {
            Device &device = *m_devices[i];
            const auto reading = read(*device.player);
            if (!reading || !device.joined || reading->positionNs <= 0) {
                line += QStringLiteral("  g%1=n/a").arg(i + 1);
                csv += QStringLiteral(",");
                continue;
            }
            const double offsetMs = double(offsetBetween(*reference, *reading)) / 1e6;
            const double clockErrorUs = clockErrorMicroseconds(device);
            line += QStringLiteral("  g%1=%2ms(clk %3us)").arg(i + 1).arg(fixed2(offsetMs)).arg(clockErrorUs, 0, 'f', 0);
            csv += QStringLiteral(",%1").arg(offsetMs, 0, 'f', 3);
            if (warm) {
                device.errorsMs.push_back(offsetMs);
            }
        }
        if (qRound(seconds * 4) % 4 == 0) {
            QTextStream(stdout) << line << Qt::endl;
        }
        m_csvRows.append(csv);
    }

    /// Error of the clock estimate of a guest, in microseconds. Only the simulation knows the true offset.
    double clockErrorMicroseconds(const Device &device) const
    {
        const ClockSyncEstimator &estimate = device.guest->clockSync();
        if (!estimate.hasEstimate()) {
            return 0;
        }
        // The host uses the system clock, so the true offset is the system clock minus the clock of the guest.
        const qint64 trueOffsetNs = m_systemClock.nowNs() - device.clock->nowNs();
        return double(estimate.offsetNs() - trueOffsetNs) / 1e3;
    }

    void finish()
    {
        QTextStream out(stdout);
        out << Qt::endl << "Offset of each guest to the host after " << m_settings.warmupSeconds << " s (ms):" << Qt::endl;
        for (std::size_t i = 0; i < m_devices.size(); ++i) {
            std::vector<double> values = m_devices[i]->errorsMs;
            if (values.empty()) {
                out << "  guest " << i + 1 << ": no samples" << Qt::endl;
                continue;
            }
            double sum = 0;
            for (double v : values) {
                sum += v;
            }
            const double mean = sum / double(values.size());
            double square = 0;
            for (double v : values) {
                square += (v - mean) * (v - mean);
            }
            std::vector<double> absolute;
            for (double v : values) {
                absolute.push_back(std::abs(v));
            }
            std::sort(absolute.begin(), absolute.end());
            out << "  guest " << i + 1 << ": samples " << values.size() << ", mean " << fixed2(mean) << ", std dev "
                << fixed2(std::sqrt(square / double(values.size()))) << ", p95 abs "
                << fixed2(absolute[std::size_t(double(absolute.size() - 1) * 0.95)]) << ", max abs "
                << fixed2(absolute.back()) << Qt::endl;
        }
        out << Qt::endl << "Corrections of each guest (the seeks can break the audio, the changes of the speed do not):" << Qt::endl;
        for (std::size_t i = 0; i < m_devices.size(); ++i) {
            const SyncGuest::Stats &stats = m_devices[i]->guest->stats();
            out << "  guest " << i + 1 << ": seeks " << stats.seeks << ", speed changes " << stats.speedChanges << ", waits for data "
                << stats.waits << Qt::endl;
        }
        writeCsv();
        QCoreApplication::quit();
    }

    void writeCsv()
    {
        if (m_settings.csvPath.isEmpty()) {
            return;
        }
        QFile file(m_settings.csvPath);
        if (!file.open(QIODevice::WriteOnly | QIODevice::Text)) {
            qWarning().noquote() << "Cannot write" << m_settings.csvPath << ":" << file.errorString();
            return;
        }
        QTextStream out(&file);
        out << "seconds";
        for (std::size_t i = 0; i < m_devices.size(); ++i) {
            out << ",guest" << i + 1 << "_offset_ms";
        }
        out << Qt::endl;
        for (const QString &row : m_csvRows) {
            out << row << Qt::endl;
        }
    }

    Settings m_settings;
    QString m_trackPath;
    SystemClock m_systemClock;
    QElapsedTimer m_wall;
    std::unique_ptr<MpvPlayer> m_hostPlayer;
    std::unique_ptr<MpvSyncPlayer> m_hostSyncPlayer;
    std::unique_ptr<SyncHost> m_host;
    std::vector<std::unique_ptr<Device>> m_devices;
    QStringList m_csvRows;
};
} // namespace

int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);
    // mpv needs the numeric locale "C".
    std::setlocale(LC_NUMERIC, "C");

    QCommandLineParser parser;
    parser.setApplicationDescription(
        QStringLiteral("Run a host and guests of a group on a simulated network and print the playback offset."));
    parser.addHelpOption();
    const Settings defaults;
    const auto addValue = [&parser](const QString &name, const QString &description, const QString &value) {
        parser.addOption({name, description, name, value});
    };
    addValue(QStringLiteral("guests"), QStringLiteral("Number of guests."), QString::number(defaults.guests));
    addValue(QStringLiteral("delay-ms"), QStringLiteral("Delay of each direction in ms."), QString::number(defaults.delayMs));
    addValue(QStringLiteral("jitter-ms"), QStringLiteral("Random extra delay of each message, 0 to this value in ms."),
             QString::number(defaults.jitterMs));
    addValue(QStringLiteral("asymmetry-ms"), QStringLiteral("Extra delay from host to guest only, in ms."),
             QString::number(defaults.asymmetryMs));
    addValue(QStringLiteral("drift-ppm"), QStringLiteral("Clock rate error of the guests in ppm (alternating sign)."),
             QString::number(defaults.driftPpm));
    addValue(QStringLiteral("duration"), QStringLiteral("Test length in seconds."), QString::number(defaults.durationSeconds));
    addValue(QStringLiteral("warmup"), QStringLiteral("Seconds to leave out of the statistics."),
             QString::number(defaults.warmupSeconds));
    addValue(QStringLiteral("lead-ms"), QStringLiteral("Time between the start command and the start of the track."),
             QString::number(defaults.leadMs));
    addValue(QStringLiteral("late-join"), QStringLiteral("The last guest joins after this many seconds. 0 means no."),
             QString::number(defaults.lateJoinSeconds));
    addValue(QStringLiteral("seed"), QStringLiteral("Seed of the random delays."), QString::number(defaults.seed));
    addValue(QStringLiteral("ao"), QStringLiteral("mpv audio output."), defaults.audioOutput);
    addValue(QStringLiteral("csv"), QStringLiteral("Write the offsets to this CSV file."), QString());
    parser.process(app);

    Settings settings;
    settings.guests = parser.value(QStringLiteral("guests")).toInt();
    settings.delayMs = parser.value(QStringLiteral("delay-ms")).toDouble();
    settings.jitterMs = parser.value(QStringLiteral("jitter-ms")).toDouble();
    settings.asymmetryMs = parser.value(QStringLiteral("asymmetry-ms")).toDouble();
    settings.driftPpm = parser.value(QStringLiteral("drift-ppm")).toDouble();
    settings.durationSeconds = parser.value(QStringLiteral("duration")).toInt();
    settings.warmupSeconds = parser.value(QStringLiteral("warmup")).toInt();
    settings.leadMs = parser.value(QStringLiteral("lead-ms")).toInt();
    settings.lateJoinSeconds = parser.value(QStringLiteral("late-join")).toInt();
    settings.seed = parser.value(QStringLiteral("seed")).toULongLong();
    settings.audioOutput = parser.value(QStringLiteral("ao"));
    settings.csvPath = parser.value(QStringLiteral("csv"));
    if (settings.guests < 1 || settings.durationSeconds < 1) {
        qCritical() << "The number of guests and the duration must be 1 or more.";
        return 2;
    }

    QTemporaryDir dir;
    const QString trackPath = dir.filePath(QStringLiteral("clicks.wav"));
    QString error;
    if (!writeClickTrack(trackPath, settings.durationSeconds + settings.lateJoinSeconds + 30, &error)) {
        qCritical().noquote() << "Cannot write the test track:" << error;
        return 1;
    }

    SyncTest test(settings, trackPath);
    if (!test.setup()) {
        return 1;
    }
    test.run();
    return app.exec();
}

#include "synctest.moc"
