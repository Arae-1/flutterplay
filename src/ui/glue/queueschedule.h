// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"

#include <QDateTime>
#include <QList>
#include <QObject>
#include <QTimer>

#include <functional>

namespace Araeplay
{
/// The times of the play queue: the length of each song, the time that is left, and the clock time at which each song starts.
///
/// The object reads the queue of the player. In a group the queue of the player is a copy of the queue of the group, so the same code
/// serves both cases. The lengths come from the songs of the queue. A song with a length of 0 has an unknown length: it adds 0 to the sums,
/// and the sums then are lower limits (lengthsComplete is false).
///
/// The start times assume that the player plays now. While the player is paused, the times move forward with the clock.
/// A song that is before the current song in the play order does not start again, so its start text is empty.
///
/// The object does not change the list. The user interface reads the texts with a function, and it reads the property "revision" in the
/// same binding, so the texts are new after a change of the queue, of the position, and each second. The seconds come from a timer
/// and not from the position of the player, so a seek or a pause does not cause more updates.
class QueueSchedule : public QObject
{
    Q_OBJECT
    /// The time from the position of the player to the end of the queue, in milliseconds. It counts the rest of the current song and
    /// all later songs in the play order.
    Q_PROPERTY(qint64 remainingMs READ remainingMs NOTIFY changed)
    /// The sum of the lengths of all songs in the queue, in milliseconds.
    Q_PROPERTY(qint64 totalMs READ totalMs NOTIFY changed)
    /// False when a song of the queue has no known length.
    Q_PROPERTY(bool lengthsComplete READ lengthsComplete NOTIFY changed)
    /// The text of the time that is left, "H:MM:SS", with a "+" at the end when a length is unknown.
    Q_PROPERTY(QString remainingText READ remainingText NOTIFY changed)
    /// The text of the total length, in the same format.
    Q_PROPERTY(QString totalText READ totalText NOTIFY changed)
    /// Changes when a text of a row can be different: after each second, and after a change of the queue or of the current song.
    Q_PROPERTY(int revision READ revision NOTIFY changed)
    /// Changes when the songs of the queue changed in a way that the rows do not show with their roles (the data of a song).
    Q_PROPERTY(int contentRevision READ contentRevision NOTIFY contentChanged)
    /// A text with the widest digits of the time formats, to measure the width of the column of the times.
    Q_PROPERTY(QString widestText READ widestText CONSTANT)

public:
    /// The queue and the controller shall outlive the object.
    explicit QueueSchedule(PlayQueueModel *queue, PlaybackController *controller, QObject *parent = nullptr);

    /// Use another source of the current time. For tests. The default is QDateTime::currentDateTime().
    void setClock(std::function<QDateTime()> clock);
    /// Update the texts now, as the timer does.
    void refresh();

    qint64 remainingMs() const
    {
        return m_remainingMs;
    }
    qint64 totalMs() const
    {
        return m_totalMs;
    }
    bool lengthsComplete() const
    {
        return m_lengthsComplete;
    }
    QString remainingText() const;
    QString totalText() const;
    int revision() const
    {
        return m_revision;
    }
    int contentRevision() const
    {
        return m_contentRevision;
    }
    QString widestText() const;

    /// The length of the song in a row as text ("m:ss"), or an empty text when the length is not known.
    Q_INVOKABLE QString lengthText(int row) const;
    /// The clock time at which the song in a row starts, in the short format of the locale. "now" for the current song.
    /// An empty text for a song that does not play again, and for a row outside the queue.
    Q_INVOKABLE QString startText(int row) const;
    /// The time until the song in a row starts, in milliseconds. 0 for the current song. -1 for a song that does not play again.
    Q_INVOKABLE qint64 startOffsetMs(int row) const;

    /// A duration as "H:MM:SS". The hours are not padded.
    static QString formatLong(qint64 durationMs);

Q_SIGNALS:
    void changed();
    void contentChanged();

private:
    void update();
    qint64 durationOf(int row) const;
    /// The time that is left of the current song.
    qint64 currentRemainingMs() const;

    PlayQueueModel *m_queue;
    PlaybackController *m_controller;
    std::function<QDateTime()> m_clock;
    QTimer m_timer;
    QList<qint64> m_startOffsetsMs;
    qint64 m_remainingMs = 0;
    qint64 m_totalMs = 0;
    bool m_lengthsComplete = true;
    int m_revision = 0;
    int m_contentRevision = 0;
};
} // namespace Araeplay
