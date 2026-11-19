// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/songlinks.h"

#include "core/player/playbackcontroller.h"
#include "ui/glue/songdetails.h"

namespace Araeplay
{
SongLinks::SongLinks(SongDetails *details, PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_details(details)
    , m_controller(controller)
{
    connect(m_controller, &PlaybackController::currentSongInfoChanged, this, &SongLinks::update);
    connect(m_details, &SongDetails::found, this, [this](const Song &song) {
        if (m_asked.remove(song.id)) {
            m_answers.insert(song.id, Ids{song.artistId, song.albumId});
            ++m_revision;
            Q_EMIT revisionChanged();
            update();
        }
    });
    connect(m_details, &SongDetails::missing, this, [this](const QString &songId) {
        if (m_asked.remove(songId)) {
            m_answers.insert(songId, Ids{});
            ++m_revision;
            Q_EMIT revisionChanged();
            update();
        }
    });
    update();
}

void SongLinks::request(const QString &songId)
{
    if (!songId.isEmpty() && !m_answers.contains(songId) && !m_asked.contains(songId)) {
        m_asked.insert(songId);
        m_details->request({songId});
    }
}

QString SongLinks::artistIdOf(const QString &songId) const
{
    return m_answers.value(songId).artistId;
}

QString SongLinks::albumIdOf(const QString &songId) const
{
    return m_answers.value(songId).albumId;
}

void SongLinks::reset()
{
    m_answers.clear();
    m_asked.clear();
    ++m_revision;
    Q_EMIT revisionChanged();
    update();
}

void SongLinks::update()
{
    Ids ids;
    if (m_controller->hasSong()) {
        const Song song = m_controller->queue()->currentSong();
        ids = {song.artistId, song.albumId};
        if (!song.isRadio() && (ids.artistId.isEmpty() || ids.albumId.isEmpty())) {
            const auto answer = m_answers.constFind(song.id);
            if (answer != m_answers.constEnd()) {
                // Keep the ids that the song has. The answer fills only the ids that are missing.
                if (ids.artistId.isEmpty()) {
                    ids.artistId = answer->artistId;
                }
                if (ids.albumId.isEmpty()) {
                    ids.albumId = answer->albumId;
                }
            } else {
                request(song.id);
            }
        }
    }
    if (ids.artistId != m_artistId || ids.albumId != m_albumId) {
        m_artistId = ids.artistId;
        m_albumId = ids.albumId;
        Q_EMIT changed();
    }
}
} // namespace Araeplay
