// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/starttrace.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QObject>
#include <QTimer>

#include <bitset>

Q_LOGGING_CATEGORY(startLog, "flutterplay.start", QtWarningMsg)

namespace Flutterplay
{
namespace
{
using Reason = StartTrace::Reason;
using Step = StartTrace::Step;

constexpr int kGapTickMs = 10;
/// The clock of a request that has no audio stops after this time.
constexpr qint64 kGapLimitMs = 30000;

const char *reasonName(Reason reason)
{
    switch (reason) {
    case Reason::Click:
        return "click";
    case Reason::Next:
        return "next";
    case Reason::Previous:
        return "previous";
    case Reason::Auto:
        return "auto";
    case Reason::Jump:
        return "jump";
    case Reason::Group:
        return "group";
    }
    return "";
}

const char *stepName(Step step)
{
    switch (step) {
    case Step::QueueChanged:
        return "queue-changed";
    case Step::CurrentSongChanged:
        return "current-song-changed";
    case Step::Loadfile:
        return "loadfile";
    case Step::MpvStartFile:
        return "mpv-start-file";
    case Step::MpvFileLoaded:
        return "mpv-file-loaded";
    case Step::FirstAudio:
        return "first-audio";
    case Step::BarUpdated:
        return "bar-updated";
    case Step::FirstFrame:
        return "first-frame";
    case Step::CoverShown:
        return "cover-shown";
    case Step::NotificationSent:
        return "notification-sent";
    }
    return "";
}

/// The state of the open request, and the timer that measures the gaps of the event loop.
class Request : public QObject
{
public:
    enum class Phase {
        Idle, ///< No request.
        Requested, ///< The request began, and the player has no load command for it.
        Loaded, ///< The player has the load command, and the audio did not start.
        Playing, ///< The audio started.
    };

    explicit Request(QObject *parent)
        : QObject(parent)
    {
        m_timer.setTimerType(Qt::PreciseTimer);
        m_timer.setInterval(kGapTickMs);
        connect(&m_timer, &QTimer::timeout, this, &Request::tick);
    }

    void begin(Reason reason, const QString &songId, bool playerLoads)
    {
        m_songId = songId;
        m_logged.reset();
        m_phase = playerLoads ? Phase::Loaded : Phase::Requested;
        m_clock.start();
        m_lastTick = 0;
        m_gapMax = 0;
        m_gapAt = 0;
        m_timer.start();
        write(QStringLiteral("request"), QStringLiteral("reason=") + QLatin1String(reasonName(reason)));
    }

    Phase phase() const
    {
        return m_phase;
    }

    bool step(Step step, const QString &detail)
    {
        const std::size_t bit = static_cast<std::size_t>(step);
        if (m_phase == Phase::Idle || m_logged.test(bit) || !allowed(step)) {
            return false;
        }
        m_logged.set(bit);
        switch (step) {
        case Step::Loadfile:
            m_phase = Phase::Loaded;
            break;
        case Step::FirstAudio:
            m_phase = Phase::Playing;
            m_timer.stop();
            write(QStringLiteral("first-audio"), detail);
            write(QStringLiteral("event-loop-gap"), QStringLiteral("max=%1ms at=%2ms").arg(m_gapMax).arg(m_gapAt));
            return true;
        default:
            break;
        }
        write(QLatin1String(stepName(step)), detail);
        return true;
    }

private:
    /// A step of the start counts only in its phase. This keeps the later seeks and the changes of the queue out of the trace.
    bool allowed(Step step) const
    {
        switch (step) {
        case Step::QueueChanged:
        case Step::CurrentSongChanged:
        case Step::Loadfile:
            return m_phase == Phase::Requested || (step == Step::QueueChanged && m_phase == Phase::Loaded);
        case Step::MpvStartFile:
        case Step::MpvFileLoaded:
        case Step::FirstAudio:
            return m_phase == Phase::Loaded;
        case Step::BarUpdated:
        case Step::FirstFrame:
        case Step::CoverShown:
        case Step::NotificationSent:
            return true;
        }
        return false;
    }

    void write(const QString &name, const QString &detail)
    {
        const double ms = static_cast<double>(m_clock.nsecsElapsed()) / 1.0e6;
        QString line = name + QStringLiteral(" t=") + QString::number(ms, 'f', 1) + QStringLiteral("ms song=") + m_songId;
        if (!detail.isEmpty()) {
            line += QLatin1Char(' ') + detail;
        }
        qCDebug(startLog).noquote() << line;
    }

    void tick()
    {
        const qint64 now = m_clock.elapsed();
        const qint64 gap = now - m_lastTick - kGapTickMs;
        if (gap > m_gapMax) {
            m_gapMax = gap;
            m_gapAt = now;
        }
        m_lastTick = now;
        if (now > kGapLimitMs) {
            m_timer.stop();
        }
    }

    Phase m_phase = Phase::Idle;
    QString m_songId;
    std::bitset<16> m_logged;
    QElapsedTimer m_clock;
    QTimer m_timer;
    qint64 m_lastTick = 0;
    qint64 m_gapMax = 0;
    qint64 m_gapAt = 0;
};

Request &request()
{
    static Request *instance = new Request(QCoreApplication::instance());
    return *instance;
}
} // namespace

void StartTrace::begin(Reason reason, const QString &songId, bool playerLoads)
{
    if (enabled() && QCoreApplication::instance()) {
        request().begin(reason, songId, playerLoads);
    }
}

bool StartTrace::awaitsLoad()
{
    return enabled() && QCoreApplication::instance() && request().phase() == Request::Phase::Requested;
}

bool StartTrace::step(Step step, const QString &detail)
{
    return enabled() && QCoreApplication::instance() && request().step(step, detail);
}
} // namespace Flutterplay
