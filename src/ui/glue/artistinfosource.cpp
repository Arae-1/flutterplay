// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/artistinfosource.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"

#include <QDateTime>

namespace Araeplay
{
namespace
{
/// Read the answer of the cache and the similar artists of the library. This runs on the thread of the library.
/// "offline" limits the similar artists to the ones that are ready offline.
ArtistInfoView readView(LibraryStore &store, const QString &artistId, bool offline)
{
    ArtistInfoView view;
    view.stored = ArtistInfoStore(store).load(artistId);
    for (const QString &id : std::as_const(view.stored.similarIds)) {
        // A similar artist that the library does not have is left out. The query for one artist gives one row or none.
        if (id == artistId) {
            continue;
        }
        LibraryQuery query;
        query.entity = LibraryEntity::Artist;
        query.artistId = id;
        query.playableOnly = offline;
        const QVariantList rows = store.fetch(query, 0, 1);
        if (!rows.isEmpty()) {
            view.similarArtists.append(rows.constFirst());
        }
    }
    return view;
}
} // namespace

ArtistInfoSource::ArtistInfoSource(QObject *parent)
    : QObject(parent)
{
}

void ArtistInfoSource::setSession(Session *session)
{
    if (m_session == session) {
        return;
    }
    if (m_session) {
        disconnect(m_session, nullptr, this, nullptr);
        disconnect(m_session->offlineMode(), nullptr, this, nullptr);
    }
    m_session = session;
    if (m_session) {
        // The information belongs to one server.
        connect(m_session, &Session::libraryChanged, this, &ArtistInfoSource::reload);
        // The offline mode changes the similar artists that are there, and the way back to online mode may find an old answer.
        connect(m_session->offlineMode(), &OfflineMode::stateChanged, this, &ArtistInfoSource::reload);
    }
    Q_EMIT sessionChanged();
    reload();
}

void ArtistInfoSource::setArtistId(const QString &artistId)
{
    if (m_artistId != artistId) {
        m_artistId = artistId;
        Q_EMIT artistIdChanged();
        reload();
    }
}

void ArtistInfoSource::setEnabled(bool enabled)
{
    if (m_enabled != enabled) {
        m_enabled = enabled;
        Q_EMIT enabledChanged();
        reload();
    }
}

void ArtistInfoSource::setLoading(bool loading)
{
    if (m_loading != loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void ArtistInfoSource::show(const ArtistInfoView &view)
{
    m_biography = view.stored.biography;
    m_lastFmUrl = view.stored.lastFmUrl;
    m_musicBrainzUrl = view.stored.musicBrainzUrl();
    m_similarArtists = view.similarArtists;
    Q_EMIT infoChanged();
}

void ArtistInfoSource::reload()
{
    ++m_generation;
    setLoading(false);
    LibraryService *library = m_session ? m_session->library() : nullptr;
    // Without the option the object shows nothing and asks for nothing. It does not read the cache either.
    if (!m_enabled || m_artistId.isEmpty() || !library) {
        show({});
        return;
    }
    const int generation = m_generation;
    const QString artistId = m_artistId;
    const bool offline = m_session->offlineMode()->isOffline();
    library->run<ArtistInfoView>(
        [artistId, offline](LibraryStore &store) {
            return readView(store, artistId, offline);
        },
        this,
        [this, generation](ArtistInfoView view) {
            if (generation != m_generation) {
                return;
            }
            show(view);
            fetch(view.stored.isStored() ? view.stored.fetchedAtMs : 0);
        });
}

void ArtistInfoSource::fetch(qint64 cachedAtMs)
{
    SubsonicClient *client = m_session ? m_session->subsonic() : nullptr;
    LibraryService *library = m_session ? m_session->library() : nullptr;
    const bool offline = m_session && m_session->offlineMode()->isOffline();
    if (!m_enabled || !client || !library || offline || m_loading) {
        return;
    }
    if (cachedAtMs > 0 && QDateTime::currentMSecsSinceEpoch() - cachedAtMs < kLifetimeMs) {
        return;
    }
    const int generation = ++m_generation;
    const QString artistId = m_artistId;
    setLoading(true);
    client->getArtistInfo(artistId, kSimilarCount, this, [this, generation, artistId](ApiResult<ArtistInfo> result) {
        if (generation != m_generation) {
            return;
        }
        setLoading(false);
        LibraryService *library = m_session ? m_session->library() : nullptr;
        if (!result.ok() || !library) {
            return;
        }
        const ArtistInfo info = result.value();
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        // The page shows what the cache holds after the write, so a cache hit and a new answer show the same way.
        library->run<ArtistInfoView>(
            [artistId, info, now](LibraryStore &store) {
                ArtistInfoStore(store).save(artistId, info, now);
                return readView(store, artistId, false);
            },
            this,
            [this, generation](ArtistInfoView view) {
                if (generation == m_generation) {
                    show(view);
                }
            });
    });
}
} // namespace Araeplay
