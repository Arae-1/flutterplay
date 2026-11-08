// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/songlinks.h"

#include "core/api/subsonicclient.h"
#include "core/player/playbackcontroller.h"
#include "ui/glue/session.h"

namespace Araeplay
{
SongLinks::SongLinks(Session *session, PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_controller(controller)
{
    connect(m_controller, &PlaybackController::currentSongInfoChanged, this, &SongLinks::update);
    update();
}

void SongLinks::reset()
{
    ++m_serial;
    m_answers.clear();
    m_asked.clear();
    update();
}

void SongLinks::update()
{
    Ids ids;
    if (m_controller->hasSong()) {
        const Song song = m_controller->queue()->currentSong();
        ids = {song.artistId, song.albumId};
        if (ids.artistId.isEmpty() || ids.albumId.isEmpty()) {
            const auto answer = m_answers.constFind(song.id);
            if (answer != m_answers.constEnd()) {
                // Keep the ids that the song has. The answer fills only the ids that are missing.
                if (ids.artistId.isEmpty()) {
                    ids.artistId = answer->artistId;
                }
                if (ids.albumId.isEmpty()) {
                    ids.albumId = answer->albumId;
                }
            } else if (!song.id.isEmpty()) {
                lookUp(song.id);
            }
        }
    }
    if (ids.artistId != m_artistId || ids.albumId != m_albumId) {
        m_artistId = ids.artistId;
        m_albumId = ids.albumId;
        Q_EMIT changed();
    }
}

void SongLinks::lookUp(const QString &songId)
{
    SubsonicClient *client = m_session->subsonic();
    if (!client || m_asked.contains(songId)) {
        return;
    }
    m_asked.insert(songId);
    const quint64 serial = m_serial;
    client->getSong(songId, this, [this, serial, songId](ApiResult<Song> result) {
        if (serial != m_serial) {
            return;
        }
        m_asked.remove(songId);
        m_answers.insert(songId, result.ok() ? Ids{result.value().artistId, result.value().albumId} : Ids{});
        update();
    });
}
} // namespace Araeplay
