// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/records.h"

#include <QObject>
#include <QVariant>

namespace Araeplay
{
class Playback;
class Search;
class Session;

/// The marks that the user sets on library items: stars (favorites) on songs, albums, and artists, and the rating of a song.
///
/// A mark takes effect at once. The object writes it to the library cache and to the copies of the song in the play queue and
/// in the search results, and then the queue of writes (WriteQueue) sends the call to the server. The lists that read the cache show the
/// mark when the cache has changed. In offline mode, or when the connection fails, the queue keeps the call for the server, and the mark
/// stays. When the server refuses the call, the object puts the earlier value back everywhere and sets errorMessage.
/// The user interface shows this text.
///
/// The "items" in the functions below are Song, Album, or Artist values, for example from LibraryModel::item().
/// The session, the playback object, and the search object must outlive this object.
class Annotations : public QObject
{
    Q_OBJECT
    /// The reason that the last mark failed, as a translated text. Empty when there is none.
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)

public:
    Annotations(Session *session, Playback *playback, Search *search, QObject *parent = nullptr);

    QString errorMessage() const
    {
        return m_errorMessage;
    }

    /// Star an item or take its star away. The item can be a Song, an Album, or an Artist.
    Q_INVOKABLE void setStarred(const QVariant &item, bool starred);
    /// Set the rating of a song from 1 to 5. A rating of 0 takes the rating away.
    Q_INVOKABLE void setRating(const QVariant &song, int rating);
    Q_INVOKABLE void dismissError();

Q_SIGNALS:
    void errorChanged();

private:
    /// What the object needs to know of an item.
    struct Target {
        ItemKind kind = ItemKind::Song;
        QString id;
        QString name;
        bool valid = false;
    };
    static Target targetOf(const QVariant &item);

    /// Change the copies of an item in the play queue and in the search results. The cache is not part of this.
    void applyStar(ItemKind kind, const QString &id, const QString &starredAt);
    void applyRating(const QString &id, int rating);
    /// Put an earlier value back into the cache after a failed call, and tell the lists.
    void restoreStar(const Target &target, const QString &starredAt);
    void restoreRating(const QString &songId, int rating);
    void setError(const QString &message);

    Session *m_session;
    Playback *m_playback;
    Search *m_search;
    QString m_errorMessage;
};
} // namespace Araeplay
