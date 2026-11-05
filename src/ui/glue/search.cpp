// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/search.h"

#include "core/api/subsonicclient.h"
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
