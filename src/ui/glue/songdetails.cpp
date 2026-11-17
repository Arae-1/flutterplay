// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/songdetails.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "ui/glue/session.h"

namespace Araeplay
{
namespace
{
/// The most calls of getSong that run at the same time.
constexpr int kMaxParallelRequests = 4;
} // namespace

SongDetails::SongDetails(Session *session, QObject *parent)
    : QObject(parent)
    , m_session(session)
{
}

void SongDetails::reset()
{
    ++m_serial;
    m_pending.clear();
    m_waiting.clear();
    m_missing.clear();
    m_running = 0;
}

void SongDetails::request(const QStringList &songIds)
{
    QStringList fresh;
    for (const QString &songId : songIds) {
        if (songId.isEmpty() || m_pending.contains(songId)) {
            continue;
        }
        m_pending.insert(songId);
        if (m_missing.contains(songId)) {
            // The answer comes after this call returns, so the caller is never called while it asks.
            const quint64 serial = m_serial;
            QMetaObject::invokeMethod(
                this,
                [this, serial, songId]() {
                    if (serial == m_serial) {
                        finish(songId, std::nullopt);
                    }
                },
                Qt::QueuedConnection);
            continue;
        }
        fresh.append(songId);
    }
    if (fresh.isEmpty()) {
        return;
    }
    LibraryService *library = m_session->library();
    if (!library) {
        const quint64 serial = m_serial;
        QMetaObject::invokeMethod(
            this,
            [this, serial, fresh]() {
                if (serial == m_serial) {
                    m_waiting.append(fresh);
                    askServer();
                }
            },
            Qt::QueuedConnection);
        return;
    }
    const quint64 serial = m_serial;
    library->run<QList<Song>>(
        [fresh](LibraryStore &store) {
            return store.songsByIds(fresh);
        },
        this,
        [this, serial, fresh](QList<Song> songs) {
            if (serial != m_serial) {
                return;
            }
            QSet<QString> cached;
            for (const Song &song : songs) {
                cached.insert(song.id);
                finish(song.id, song);
            }
            for (const QString &songId : fresh) {
                if (!cached.contains(songId)) {
                    m_waiting.append(songId);
                }
            }
            askServer();
        });
}

void SongDetails::askServer()
{
    while (m_running < kMaxParallelRequests && !m_waiting.isEmpty()) {
        const QString songId = m_waiting.takeFirst();
        SubsonicClient *client = m_session->subsonic();
        if (!client) {
            finish(songId, std::nullopt);
            continue;
        }
        ++m_running;
        const quint64 serial = m_serial;
        client->getSong(songId, this, [this, serial, songId](ApiResult<Song> result) {
            if (serial != m_serial) {
                return;
            }
            --m_running;
            finish(songId, result.ok() ? std::optional<Song>(result.value()) : std::nullopt);
            askServer();
        });
    }
}

void SongDetails::finish(const QString &songId, const std::optional<Song> &song)
{
    m_pending.remove(songId);
    if (song) {
        Q_EMIT found(*song);
    } else {
        m_missing.insert(songId);
        Q_EMIT missing(songId);
    }
}
} // namespace Araeplay
