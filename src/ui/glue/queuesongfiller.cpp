// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/queuesongfiller.h"

#include "core/queue/playqueuemodel.h"
#include "ui/glue/songdetails.h"

#include <QSet>

namespace Araeplay
{
QueueSongFiller::QueueSongFiller(PlayQueueModel *queue, SongDetails *details, QObject *parent)
    : QObject(parent)
    , m_queue(queue)
    , m_details(details)
{
    connect(m_queue, &PlayQueueModel::contentChanged, this, &QueueSongFiller::requestBareSongs);
    connect(m_details, &SongDetails::found, this, [this](const Song &known) {
        m_queue->updateSong(known.id, [&known](Song &song) {
            if (isBare(song)) {
                song = filled(song, known);
            }
        });
    });
    requestBareSongs();
}

bool QueueSongFiller::isBare(const Song &song)
{
    return !song.isRadio() && !song.id.isEmpty() && song.artistId.isEmpty() && song.albumId.isEmpty();
}

Song QueueSongFiller::filled(const Song &bare, const Song &known)
{
    Song result = known;
    // The group gave these values. Every device shows the same ones.
    if (!bare.title.isEmpty()) {
        result.title = bare.title;
    }
    if (!bare.artistName.isEmpty()) {
        result.artistName = bare.artistName;
    }
    if (!bare.albumName.isEmpty()) {
        result.albumName = bare.albumName;
    }
    if (bare.durationMs > 0) {
        result.durationMs = bare.durationMs;
    }
    if (!bare.coverArtId.isEmpty()) {
        result.coverArtId = bare.coverArtId; // The cover of the row is loaded already.
    }
    return result;
}

void QueueSongFiller::requestBareSongs()
{
    QStringList ids;
    QSet<QString> seen;
    for (int row = 0; row < m_queue->count(); ++row) {
        const Song song = m_queue->songAt(row);
        if (isBare(song) && !seen.contains(song.id)) {
            seen.insert(song.id);
            ids.append(song.id);
        }
    }
    if (!ids.isEmpty()) {
        m_details->request(ids);
    }
}
} // namespace Araeplay
