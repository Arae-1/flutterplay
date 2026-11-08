// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/queueschedule.h"

#include "core/library/song.h"

#include <KLocalizedString>

#include <QLocale>

#include <algorithm>

namespace Araeplay
{
QueueSchedule::QueueSchedule(PlayQueueModel *queue, PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_queue(queue)
    , m_controller(controller)
    , m_clock([]() { return QDateTime::currentDateTime(); })
{
    m_timer.setInterval(1000);
    connect(&m_timer, &QTimer::timeout, this, &QueueSchedule::update);
    const auto onContent = [this]() {
        update();
        ++m_contentRevision;
        Q_EMIT contentChanged();
    };
    connect(m_queue, &PlayQueueModel::contentChanged, this, onContent);
    connect(m_queue, &PlayQueueModel::currentSongDataChanged, this, onContent);
    connect(m_queue, &PlayQueueModel::currentIndexChanged, this, &QueueSchedule::update);
    connect(m_queue, &PlayQueueModel::shuffleChanged, this, &QueueSchedule::update);
    connect(m_controller, &PlaybackController::durationChanged, this, &QueueSchedule::update);
    update();
}

void QueueSchedule::setClock(std::function<QDateTime()> clock)
{
    m_clock = std::move(clock);
    update();
}

void QueueSchedule::refresh()
{
    update();
}

qint64 QueueSchedule::durationOf(int row) const
{
    return qMax<qint64>(0, m_queue->songAt(row).durationMs);
}

qint64 QueueSchedule::currentRemainingMs() const
{
    const int current = m_queue->currentIndex();
    if (current < 0) {
        return 0;
    }
    // The player knows the length of the stream. The song record is the length that the server gave. The group has no stream length
    // on every device, so the record is the fallback.
    const qint64 length = m_controller->durationMs() > 0 ? m_controller->durationMs() : durationOf(current);
    return qMax<qint64>(0, length - m_controller->positionMs());
}

void QueueSchedule::update()
{
    const int rowCount = m_queue->count();
    if (rowCount > 0) {
        if (!m_timer.isActive()) {
            m_timer.start();
        }
    } else {
        m_timer.stop();
    }
    m_startOffsetsMs.assign(rowCount, -1);
    qint64 total = 0;
    bool complete = true;
    for (int row = 0; row < rowCount; ++row) {
        const qint64 length = durationOf(row);
        total += length;
        complete = complete && length > 0;
    }
    const int current = m_queue->currentIndex();
    if (current >= 0 && current < rowCount) {
        m_startOffsetsMs[current] = 0;
    }
    qint64 remaining = currentRemainingMs();
    for (const int row : m_queue->upcomingRows()) {
        if (row >= 0 && row < rowCount && m_startOffsetsMs.at(row) < 0) {
            m_startOffsetsMs[row] = remaining;
        }
        remaining += durationOf(row);
    }
    // The text of a row depends on the clock, so the revision changes at every call. The sums change the texts of the footer only
    // when their values change.
    m_totalMs = total;
    m_remainingMs = remaining;
    m_lengthsComplete = complete;
    ++m_revision;
    Q_EMIT changed();
}

QString QueueSchedule::formatLong(qint64 durationMs)
{
    const qint64 seconds = qMax<qint64>(durationMs, 0) / 1000;
    return QStringLiteral("%1:%2:%3")
        .arg(seconds / 3600)
        .arg((seconds / 60) % 60, 2, 10, QLatin1Char('0'))
        .arg(seconds % 60, 2, 10, QLatin1Char('0'));
}

QString QueueSchedule::remainingText() const
{
    return formatLong(m_remainingMs) + (m_lengthsComplete ? QString() : QStringLiteral("+"));
}

QString QueueSchedule::totalText() const
{
    return formatLong(m_totalMs) + (m_lengthsComplete ? QString() : QStringLiteral("+"));
}

QString QueueSchedule::widestText() const
{
    const QString clock = QLocale().toString(QTime(10, 48), QLocale::ShortFormat);
    const QString length = QStringLiteral("00:00:00");
    const QString now = i18nc("@info the song plays now", "now");
    return std::max({clock, length, now}, [](const QString &a, const QString &b) { return a.size() < b.size(); });
}

QString QueueSchedule::lengthText(int row) const
{
    const qint64 length = durationOf(row);
    return length > 0 ? formatDuration(length) : QString();
}

qint64 QueueSchedule::startOffsetMs(int row) const
{
    if (row < 0 || row >= m_startOffsetsMs.size()) {
        return -1;
    }
    return m_startOffsetsMs.at(row);
}

QString QueueSchedule::startText(int row) const
{
    const qint64 offset = startOffsetMs(row);
    if (offset < 0) {
        return {};
    }
    if (offset == 0) {
        return i18nc("@info the song plays now", "now");
    }
    return QLocale().toString(m_clock().addMSecs(offset).time(), QLocale::ShortFormat);
}
} // namespace Araeplay
