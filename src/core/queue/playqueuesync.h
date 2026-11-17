// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/records.h"
#include "core/api/subsonicclient.h"
#include "core/queue/playqueuemodel.h"

#include <QObject>
#include <QTimer>

#include <functional>

namespace Araeplay
{
/// Keeps the play queue in step with the play queue that the server stores for the user.
///
/// restore() reads the stored queue once. The sync does not write before this read has worked, because an
/// empty local queue would erase the stored queue. A queue that the user changes before the answer comes wins:
/// the sync then keeps the local queue and writes it.
///
/// After the read, the sync writes the queue after each change of the queue or of the current song
/// (after a short delay, so that a burst of changes gives one write), on pause, and at an interval
/// while a song plays. A write replaces the stored queue of the user, also for other apps.
/// A write that fails is sent again at the next trigger.
///
/// The sync also gives each queue that it writes to a function for a local copy (setLocalSaveFunction). The server wins: the local copy
/// only fills the queue when the stored queue cannot be read (useLocalCopy()). The writes to the local copy start when the stored queue was
/// read or skipped, or when useLocalCopy() was called. So an empty queue never replaces the local copy at the start.
/// A stored queue that the sync restores goes to the local copy too.
///
/// The position of the current song comes from setPositionMs(). The sync does not know the player.
class PlayQueueSync : public QObject
{
    Q_OBJECT

public:
    struct Timing {
        int saveDelayMs = 2000; ///< The wait after a change of the queue before the write.
        int positionIntervalMs = 15000; ///< The interval of the writes while a song plays.
    };

    /// The function that writes the queue. The default is SubsonicClient::savePlayQueue(). The application sets another one that keeps
    /// the last queue while the server cannot be reached (WriteQueue). The function calls "done" once. A result with a value means that
    /// the queue is stored, on the server or in the queue of writes.
    using SaveFunction = std::function<void(const QStringList &songIds, int currentIndex, qint64 positionMs, std::function<void(ApiResult<Nothing>)> done)>;

    /// The function that stores the local copy of the queue. It gets the same arguments as the write to the server, and has no answer.
    using LocalSaveFunction = std::function<void(const QStringList &songIds, int currentIndex, qint64 positionMs)>;

    /// The client and the queue must outlive the sync.
    PlayQueueSync(SubsonicClient *client, PlayQueueModel *queue, QObject *parent = nullptr);
    PlayQueueSync(SubsonicClient *client, PlayQueueModel *queue, const Timing &timing, QObject *parent = nullptr);

    void setSaveFunction(SaveFunction save)
    {
        m_save = std::move(save);
    }

    void setLocalSaveFunction(LocalSaveFunction save)
    {
        m_saveLocal = std::move(save);
    }

    /// True when the sync writes the queue: the stored queue was read (or skipped). A read that failed leaves this false. Call restore()
    /// again when the server is back. The writes that the user made in the meantime win (see below).
    bool isEnabled() const
    {
        return m_enabled;
    }

    /// Read the stored queue. A call while a read runs does nothing. The signal restored() comes when the local queue is still untouched
    /// and the stored queue has songs.
    void restore();

    /// Use the local copy of the queue after the signal restoreFailed(). The copy can be empty. It starts the writes to the local copy.
    /// The signal restored() comes when the local queue is still untouched and the copy has songs. The sync still does not write to the
    /// server: the next successful restore() reads the stored queue, and the stored queue replaces the local queue when the user did not
    /// change the queue since. The call does nothing when the stored queue was read in the meantime.
    void useLocalCopy(const ServerPlayQueue &copy);

    /// Do not read the stored queue. The sync then writes the queue after the first change of the local queue.
    /// Use it instead of restore().
    void skipRestore()
    {
        m_enabled = true;
    }

    /// Change the interval of the writes while a song plays. A running interval starts again.
    void setPositionIntervalMs(int intervalMs)
    {
        m_positionTimer.setInterval(intervalMs);
    }

    /// The position in the current song, in milliseconds. A change of the current song sets it to 0.
    void setPositionMs(qint64 positionMs)
    {
        m_positionMs = positionMs;
    }
    /// Tell the sync whether a song plays. A change to "not playing" writes the queue at once.
    void setPlaying(bool playing);

    /// Stop the writes while the queue is not the queue of the user, for example in a group session. The changes of the queue
    /// in this time are not written, also not when the sync resumes: only a change after the resume starts a write.
    /// A write that is on its way ends normally.
    void setSuspended(bool suspended);
    bool isSuspended() const
    {
        return m_suspended;
    }

    /// Write the queue now when a write waits for its delay. Use it when the application quits.
    void flush();
    /// True while a write is on its way to the server.
    bool isSaving() const
    {
        return m_saving;
    }

Q_SIGNALS:
    /// The stored queue is to replace the local queue. The sync ignores the changes that the slots make.
    void restored(const Araeplay::ServerPlayQueue &queue);
    void restoreFailed(const Araeplay::ApiError &error);
    void saveFailed(const Araeplay::ApiError &error);
    /// A write has finished, with success or with an error.
    void saveFinished();

private:
    /// A change of the queue or of the current song.
    void handleQueueChange();
    void saveNow();

    SubsonicClient *m_client;
    PlayQueueModel *m_queue;
    QTimer m_saveTimer;
    QTimer m_positionTimer;
    qint64 m_positionMs = 0;
    bool m_enabled = false; ///< The stored queue has been read. Writes are allowed.
    bool m_localEnabled = false; ///< The local copy was used. Writes to the local copy are allowed.
    LocalSaveFunction m_saveLocal;
    bool m_localChange = false; ///< The queue changed before the read ended.
    bool m_applying = false;
    bool m_suspended = false;
    bool m_saving = false;
    bool m_restoring = false;
    SaveFunction m_save;
    bool m_savePending = false; ///< A write was due while another write was on its way.
};
} // namespace Araeplay
