// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/annotations.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "ui/glue/playback.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDateTime>

namespace Araeplay
{
Annotations::Annotations(Session *session, Playback *playback, Search *search, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_playback(playback)
    , m_search(search)
{
}

Annotations::Target Annotations::targetOf(const QVariant &item)
{
    Target target;
    if (item.canConvert<Song>()) {
        const Song song = item.value<Song>();
        target = {ItemKind::Song, song.id, song.title, !song.id.isEmpty()};
    } else if (item.canConvert<Album>()) {
        const Album album = item.value<Album>();
        target = {ItemKind::Album, album.id, album.name, !album.id.isEmpty()};
    } else if (item.canConvert<Artist>()) {
        const Artist artist = item.value<Artist>();
        target = {ItemKind::Artist, artist.id, artist.name, !artist.id.isEmpty()};
    }
    return target;
}

void Annotations::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void Annotations::dismissError()
{
    setError({});
}

void Annotations::applyStar(ItemKind kind, const QString &id, const QString &starredAt)
{
    if (kind == ItemKind::Song) {
        m_playback->queue()->updateSong(id, [&starredAt](Song &song) {
            song.starredAt = starredAt;
        });
    }
    m_search->setStarredAt(kind, id, starredAt);
}

void Annotations::applyRating(const QString &id, int rating)
{
    m_playback->queue()->updateSong(id, [rating](Song &song) {
        song.rating = rating;
    });
    m_search->setSongRating(id, rating);
}

void Annotations::setStarred(const QVariant &item, bool starred)
{
    const Target target = targetOf(item);
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!target.valid || !client || !library) {
        return;
    }
    // The text is a time stamp like the one of the server. The cache only needs it to be not empty.
    const QString starredAt = starred ? QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs) : QString();
    applyStar(target.kind, target.id, starredAt);
    setError({});

    // The cache job reads the earlier value in the same step, so that a failed call can put it back.
    // The answers come later. The server of the session may be another one by then, and its library is another object:
    // the ids mean nothing to it, and the old library may be gone.
    library->run<QString>(
        [kind = target.kind, id = target.id, starredAt](LibraryStore &store) {
            const QString previous = store.starredAt(kind, id);
            store.setStarredAt(kind, id, starredAt);
            return previous;
        },
        this,
        [this, client, target, starred](QString previous) {
            if (client != m_session->subsonic()) {
                return;
            }
            m_session->library()->notifyChanged();
            client->setStarred(target.kind, target.id, starred, this, [this, client, target, starred, previous](ApiResult<Nothing> result) {
                if (result.ok() || client != m_session->subsonic()) {
                    return;
                }
                applyStar(target.kind, target.id, previous);
                restoreStar(target, previous);
                setError(starred ? i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be added to the favorites: %2", target.name, m_session->describe(result.error()))
                                 : i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be removed from the favorites: %2", target.name, m_session->describe(result.error())));
            });
        });
}

void Annotations::restoreStar(const Target &target, const QString &starredAt)
{
    SubsonicClient *client = m_session->subsonic();
    m_session->library()->run<bool>(
        [kind = target.kind, id = target.id, starredAt](LibraryStore &store) {
            return store.setStarredAt(kind, id, starredAt);
        },
        this,
        [this, client](bool) {
            if (client == m_session->subsonic()) {
                m_session->library()->notifyChanged();
            }
        });
}

void Annotations::setRating(const QVariant &item, int rating)
{
    const Target target = targetOf(item);
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!target.valid || target.kind != ItemKind::Song || !client || !library) {
        return;
    }
    rating = qBound(0, rating, 5);
    applyRating(target.id, rating);
    setError({});

    library->run<int>(
        [id = target.id, rating](LibraryStore &store) {
            const int previous = store.songRating(id);
            store.setSongRating(id, rating);
            return previous;
        },
        this,
        [this, client, target, rating](int previous) {
            if (client != m_session->subsonic()) {
                return;
            }
            m_session->library()->notifyChanged();
            client->setRating(target.id, rating, this, [this, client, target, previous](ApiResult<Nothing> result) {
                if (result.ok() || client != m_session->subsonic()) {
                    return;
                }
                applyRating(target.id, previous);
                restoreRating(target.id, previous);
                setError(i18nc("@info %1 is the name of a song; %2 is the reason", "The rating of \"%1\" could not be saved: %2", target.name, m_session->describe(result.error())));
            });
        });
}

void Annotations::restoreRating(const QString &songId, int rating)
{
    SubsonicClient *client = m_session->subsonic();
    m_session->library()->run<bool>(
        [songId, rating](LibraryStore &store) {
            return store.setSongRating(songId, rating);
        },
        this,
        [this, client](bool) {
            if (client == m_session->subsonic()) {
                m_session->library()->notifyChanged();
            }
        });
}
} // namespace Araeplay
