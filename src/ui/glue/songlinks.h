// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QHash>
#include <QObject>
#include <QSet>
#include <QString>

namespace Araeplay
{
class PlaybackController;
class SongDetails;

/// The artist id and the album id of the current song, for the links in the user interface.
///
/// A song of a group has the names, but no ids: the group sends the song id, the title, the artist, and the album only. When the current
/// song has no artist id or no album id, the object asks SongDetails for the song (library cache first, then the server) and uses the
/// ids of the answer. The object asks once for each song id. It keeps the answer, also when nobody has such a song. Then the
/// ids stay empty, and the interface shows plain text. reset() clears the answers. The object does not write to the server.
class SongLinks : public QObject
{
    Q_OBJECT
    /// The ids of the current song. Empty when there is no song, or when the ids are not known (yet).
    Q_PROPERTY(QString artistId READ artistId NOTIFY changed)
    Q_PROPERTY(QString albumId READ albumId NOTIFY changed)

public:
    /// The details and the controller must outlive the object.
    SongLinks(SongDetails *details, PlaybackController *controller, QObject *parent = nullptr);

    QString artistId() const
    {
        return m_artistId;
    }
    QString albumId() const
    {
        return m_albumId;
    }

    /// Forget the answers. Call this when the server changes.
    void reset();

Q_SIGNALS:
    void changed();

private:
    struct Ids {
        QString artistId;
        QString albumId;
    };

    void update();

    SongDetails *m_details;
    PlaybackController *m_controller;
    /// The answers by song id. An id of a song that nobody could give has empty values.
    QHash<QString, Ids> m_answers;
    /// The song ids with a request that has not ended.
    QSet<QString> m_asked;
    QString m_artistId;
    QString m_albumId;
};
} // namespace Araeplay
