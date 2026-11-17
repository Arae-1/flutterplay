// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QObject>

namespace Araeplay
{
class PlayQueueModel;
class SongDetails;

/// Fills the songs of the play queue that have no data of the library.
///
/// A song of a group has the song id, the title, the artist, the album, and the length. It has no artist id, no album id, no star,
/// no rating, no bit rate, and no ReplayGain values. Each device reads them for itself, from its own library and its own account,
/// so the wire format of the group does not change. When songs without such data come into the queue, the object asks SongDetails
/// for them and writes the answers into the entries with PlayQueueModel::updateSong().
/// The texts and the length of the entry stay as the group gave them, so all devices show the same texts. A song that nobody
/// can give stays as it is.
class QueueSongFiller : public QObject
{
    Q_OBJECT

public:
    /// The queue and the details must outlive the object.
    QueueSongFiller(PlayQueueModel *queue, SongDetails *details, QObject *parent = nullptr);

    /// True for a song that has an id and no artist id and no album id: a song of a group that was not filled.
    static bool isBare(const Song &song);
    /// The song "known" with the texts and the length of "bare" where "bare" has them.
    static Song filled(const Song &bare, const Song &known);

private:
    void requestBareSongs();

    PlayQueueModel *m_queue;
    SongDetails *m_details;
};
} // namespace Araeplay
