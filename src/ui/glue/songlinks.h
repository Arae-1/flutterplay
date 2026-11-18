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
///
/// The interface can also ask for any other song id (a suggestion of a group): request() starts the lookup, and artistIdOf() and
/// albumIdOf() give the answer. The property `revision` changes with each answer, so a binding that reads these functions follows it.
class SongLinks : public QObject
{
    Q_OBJECT
    /// The ids of the current song. Empty when there is no song, or when the ids are not known (yet).
    Q_PROPERTY(QString artistId READ artistId NOTIFY changed)
    Q_PROPERTY(QString albumId READ albumId NOTIFY changed)
    /// Changes when an answer for any song id arrives.
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)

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

    int revision() const
    {
        return m_revision;
    }

    /// Ask for the ids of a song, once. Nothing happens when the object has asked for the id already.
    Q_INVOKABLE void request(const QString &songId);
    /// The ids of a song that request() looked up. Empty while the answer is not there and for a song that nobody has.
    /// A binding that calls this must also read `revision`.
    Q_INVOKABLE QString artistIdOf(const QString &songId) const;
    Q_INVOKABLE QString albumIdOf(const QString &songId) const;

    /// Forget the answers. Call this when the server changes.
    void reset();

Q_SIGNALS:
    void changed();
    void revisionChanged();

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
    int m_revision = 0;
};
} // namespace Araeplay
