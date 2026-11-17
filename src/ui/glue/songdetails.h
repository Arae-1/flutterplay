// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QList>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>

#include <optional>

namespace Araeplay
{
class Session;

/// The full record of a song, found by the song id.
///
/// The group sends the song id, the title, the artist, the album, and the length only. A device that needs more (the artist id,
/// the album id, the star, the ReplayGain values, the bit rate) asks this object.
/// For each song id the object reads the library cache first. The cache is read on the thread of the library, never on the
/// thread of the user interface. When the cache has no such song, the object asks the server once (getSong). The server calls
/// run in parallel up to a limit.
///
/// The object does not keep a found song, because the star and the rating of a kept song would be old. It keeps the song ids that
/// nobody could give (the server does not know the song, or it did not answer). A song id like that is not looked up again until
/// reset(). The object does not write to the server.
class SongDetails : public QObject
{
    Q_OBJECT

public:
    explicit SongDetails(Session *session, QObject *parent = nullptr);

    /// Look up the songs. The signal found() comes for each song that is found, and missing() for each song that is not.
    /// Both signals come after the call returns. A song id that is already in a request is not asked again.
    void request(const QStringList &songIds);

    /// Forget the missing song ids and ignore the answers of the requests that run. Call this when the server changes.
    void reset();

Q_SIGNALS:
    void found(const Araeplay::Song &song);
    void missing(const QString &songId);

private:
    void askServer();
    void finish(const QString &songId, const std::optional<Song> &song);

    Session *m_session;
    /// The song ids of a request that has not ended.
    QSet<QString> m_pending;
    /// The song ids that the library cache does not have and that wait for a server call.
    QStringList m_waiting;
    QSet<QString> m_missing;
    int m_running = 0;
    quint64 m_serial = 0;
};
} // namespace Araeplay
