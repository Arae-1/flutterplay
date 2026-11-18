// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/search.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "ui/glue/session.h"

namespace Araeplay
{
Search::Search(Session *session, QObject *parent)
    : QObject(parent)
    , m_session(session)
{
    // The ids of the results belong to one server.
    connect(m_session, &Session::libraryChanged, this, [this]() {
        if (m_session->subsonic() != m_client) {
            clear();
        }
    });
}

void Search::setState(State state, const QString &errorMessage)
{
    if (m_state != state || m_errorMessage != errorMessage) {
        m_state = state;
        m_errorMessage = errorMessage;
        Q_EMIT stateChanged();
    }
}

void Search::clear()
{
    ++m_run;
    m_client = m_session->subsonic();
    if (!m_query.isEmpty()) {
        m_query.clear();
        Q_EMIT queryChanged();
    }
    m_results = {};
    Q_EMIT resultsChanged();
    setState(Idle);
}

void Search::setStarredAt(ItemKind kind, const QString &id, const QString &starredAt)
{
    const auto change = [&](auto &items) {
        bool changed = false;
        for (auto &item : items) {
            if (item.id == id && item.starredAt != starredAt) {
                item.starredAt = starredAt;
                changed = true;
            }
        }
        return changed;
    };
    bool changed = false;
    switch (kind) {
    case ItemKind::Song:
        changed = change(m_results.songs);
        break;
    case ItemKind::Album:
        changed = change(m_results.albums);
        break;
    case ItemKind::Artist:
        changed = change(m_results.artists);
        break;
    }
    if (changed) {
        Q_EMIT resultsChanged();
    }
}

void Search::setSongRating(const QString &id, int rating)
{
    bool changed = false;
    for (Song &song : m_results.songs) {
        if (song.id == id && song.rating != rating) {
            song.rating = rating;
            changed = true;
        }
    }
    if (changed) {
        Q_EMIT resultsChanged();
    }
}

void Search::searchOffline(const QString &query, int run)
{
    LibraryService *library = m_session->library();
    if (!library) {
        setState(Done);
        return;
    }
    // The server is not asked. The search reads the library cache, and only what is ready offline.
    const SortSpec songSort = m_songSort;
    library->run<SearchResults>(
        [query, songSort](LibraryStore &store) {
            SearchResults results;
            LibraryQuery filter;
            filter.playableOnly = true;
            filter.text = query;
            filter.entity = LibraryEntity::Artist;
            for (const QVariant &row : store.fetch(filter, 0, kResultsPerKind)) {
                results.artists.append(row.value<Artist>());
            }
            filter.entity = LibraryEntity::Album;
            for (const QVariant &row : store.fetch(filter, 0, kResultsPerKind)) {
                results.albums.append(row.value<Album>());
            }
            filter.entity = LibraryEntity::Song;
            filter.sort = songSort;
            for (const QVariant &row : store.fetch(filter, 0, kResultsPerKind)) {
                results.songs.append(row.value<Song>());
            }
            return results;
        },
        this,
        [this, run](SearchResults results) {
            if (run != m_run) {
                return;
            }
            m_results = std::move(results);
            Q_EMIT resultsChanged();
            setState(Done);
        });
}

void Search::setSongSort(const SortSpec &sort)
{
    if (m_songSort == sort) {
        return;
    }
    m_songSort = sort;
    Q_EMIT songSortChanged();
    if (m_state != Done) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        // The library cache picks the first results in the new order, so it must read again.
        searchOffline(m_query, ++m_run);
    } else {
        Q_EMIT resultsChanged();
    }
}

void Search::search(const QString &text)
{
    const QString query = text.trimmed();
    SubsonicClient *client = m_session->subsonic();
    if (query.isEmpty() || !client) {
        clear();
        return;
    }
    m_client = client;
    const int run = ++m_run;
    if (m_query != query) {
        m_query = query;
        Q_EMIT queryChanged();
    }
    setState(Searching);
    if (m_session->offlineMode()->isOffline()) {
        searchOffline(query, run);
        return;
    }
    client->search(query, kResultsPerKind, this, [this, run](ApiResult<SearchResults> result) {
        if (run != m_run) {
            return;
        }
        if (!result.ok()) {
            setState(Failed, m_session->describe(result.error()));
            return;
        }
        m_results = result.value();
        Q_EMIT resultsChanged();
        setState(Done);
    });
}
} // namespace Araeplay
