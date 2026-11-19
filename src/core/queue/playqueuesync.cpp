// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playqueuesync.h"

namespace Araeplay
{
PlayQueueSync::PlayQueueSync(SubsonicClient *client, PlayQueueModel *queue, QObject *parent)
    : PlayQueueSync(client, queue, Timing(), parent)
{
}

PlayQueueSync::PlayQueueSync(SubsonicClient *client, PlayQueueModel *queue, const Timing &timing, QObject *parent)
    : QObject(parent)
    , m_client(client)
    , m_queue(queue)
{
    m_saveTimer.setSingleShot(true);
    m_saveTimer.setInterval(timing.saveDelayMs);
    connect(&m_saveTimer, &QTimer::timeout, this, &PlayQueueSync::saveNow);
    m_positionTimer.setInterval(timing.positionIntervalMs);
    connect(&m_positionTimer, &QTimer::timeout, this, &PlayQueueSync::saveNow);

    connect(m_queue, &PlayQueueModel::contentChanged, this, &PlayQueueSync::handleQueueChange);
    connect(m_queue, &PlayQueueModel::currentSongChanged, this, [this]() {
        m_positionMs = 0;
        handleQueueChange();
    });
}

void PlayQueueSync::setSuspended(bool suspended)
{
    m_suspended = suspended;
    if (suspended) {
        m_saveTimer.stop();
        m_savePending = false;
    }
}

void PlayQueueSync::handleQueueChange()
{
    if (m_applying || m_suspended) {
        return;
    }
    if (!m_enabled) {
        m_localChange = true;
        if (!m_localEnabled) {
            return;
        }
    }
    m_saveTimer.start();
}

void PlayQueueSync::useLocalCopy(const ServerPlayQueue &copy)
{
    if (m_enabled || m_localEnabled) {
        return;
    }
    m_localEnabled = true;
    if (m_localChange) {
        // The user changed the queue while the copy was read. The changes of the user win.
        m_saveTimer.start();
        return;
    }
    if (copy.songs.isEmpty()) {
        return;
    }
    m_applying = true;
    Q_EMIT restored(copy);
    m_applying = false;
}

void PlayQueueSync::restore()
{
    if (m_restoring) {
        return;
    }
    m_restoring = true;
    m_client->detectCapabilities(this, [this]() {
        m_client->getPlayQueue(this, [this](ApiResult<ServerPlayQueue> result) {
            m_restoring = false;
            if (!result.ok()) {
                Q_EMIT restoreFailed(result.error());
                return;
            }
            m_enabled = true;
            if (m_localChange) {
                m_localChange = false;
                m_saveTimer.start();
                return;
            }
            if (result.value().songs.isEmpty()) {
                return;
            }
            m_applying = true;
            Q_EMIT restored(result.value());
            m_applying = false;
            // The local copy follows the stored queue, so that a start without the server restores the same queue.
            if (m_saveLocal && !m_suspended) {
                QStringList ids;
                ids.reserve(result.value().songs.size());
                for (const Song &song : result.value().songs) {
                    ids.append(song.id);
                }
                m_saveLocal(ids, result.value().currentIndex, result.value().positionMs);
            }
        });
    });
}

void PlayQueueSync::setPlaying(bool playing)
{
    if (playing == m_positionTimer.isActive()) {
        return;
    }
    if (playing) {
        m_positionTimer.start();
    } else {
        m_positionTimer.stop();
        saveNow();
    }
}

void PlayQueueSync::flush()
{
    if (m_saveTimer.isActive()) {
        saveNow();
    }
}

void PlayQueueSync::saveNow()
{
    m_saveTimer.stop();
    if ((!m_enabled && !m_localEnabled) || m_suspended) {
        return;
    }
    QStringList ids;
    ids.reserve(m_queue->count());
    int currentIndex = -1;
    bool currentIsRadio = false;
    const int queueCurrent = m_queue->currentIndex();
    const QList<Song> queueSongs = m_queue->songs();
    for (int i = 0; i < queueSongs.size(); ++i) {
        const Song &song = queueSongs.at(i);
        if (song.isRadio()) {
            if (i == queueCurrent) {
                currentIsRadio = true;
            }
            continue;
        }
        if (i == queueCurrent) {
            currentIndex = static_cast<int>(ids.size());
        }
        ids.append(song.id);
    }
    if (m_queue->count() > 0 && ids.isEmpty()) {
        return;
    }
    if (currentIndex < 0 && !ids.isEmpty()) {
        currentIndex = 0;
    }
    const qint64 positionMs = currentIsRadio ? 0 : m_positionMs;
    if (m_saveLocal) {
        m_saveLocal(ids, currentIndex, positionMs);
    }
    if (!m_enabled) {
        return;
    }
    if (m_saving) {
        m_savePending = true;
        return;
    }
    m_saving = true;
    const auto finish = [this](ApiResult<Nothing> result) {
        m_saving = false;
        if (!result.ok()) {
            Q_EMIT saveFailed(result.error());
        }
        Q_EMIT saveFinished();
        if (m_savePending) {
            m_savePending = false;
            saveNow();
        }
    };
    if (m_save) {
        m_save(ids, currentIndex, positionMs, finish);
    } else {
        m_client->savePlayQueue(ids, currentIndex, positionMs, this, finish);
    }
}
} // namespace Araeplay
