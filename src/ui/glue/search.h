// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/sortspec.h"

#include <QObject>
#include <QVariantList>

namespace Araeplay
{
class Session;
class SubsonicClient;

/// A search on the server with the OpenSubsonic call search3. The call only reads. In offline mode the search reads the library cache: the
/// artists, albums, and songs that are ready offline and whose names hold the text.
///
/// A new search replaces the running one: the answer of the old search is ignored. The results stay until
/// the next search ends or clear() runs. When the server of the session goes away, the results are cleared.
class Search : public QObject
{
    Q_OBJECT
    /// The text of the last search.
    Q_PROPERTY(QString query READ query NOTIFY queryChanged)
    Q_PROPERTY(State state READ state NOTIFY stateChanged)
    /// The reason that the last search failed, as a translated text. Empty when it did not fail.
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY stateChanged)
    /// Lists of Artist, Album, and Song values.
    Q_PROPERTY(QVariantList artists READ artists NOTIFY resultsChanged)
    Q_PROPERTY(QVariantList albums READ albums NOTIFY resultsChanged)
    Q_PROPERTY(QVariantList songs READ songs NOTIFY resultsChanged)
    /// The sort order of the songs in the results (the field "relevance" keeps the order of the server). The order does not change
    /// which results come, only their order. A change does not start a new search. Offline, the library cache sorts and picks the results.
    Q_PROPERTY(Araeplay::SortSpec songSort READ songSort WRITE setSongSort NOTIFY songSortChanged)

public:
    enum State {
        Idle, ///< No search has run, or the results are cleared.
        Searching,
        Done,
        Failed,
    };
    Q_ENUM(State)

    /// The most results of each kind that one search asks for.
    static constexpr int kResultsPerKind = 30;

    /// The session must outlive the object.
    explicit Search(Session *session, QObject *parent = nullptr);

    QString query() const
    {
        return m_query;
    }
    State state() const
    {
        return m_state;
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }
    QVariantList artists() const
    {
        return toVariants(m_results.artists);
    }
    QVariantList albums() const
    {
        return toVariants(m_results.albums);
    }
    QVariantList songs() const
    {
        QList<Song> sorted = m_results.songs;
        sortSongs(sorted, m_songSort);
        return toVariants(sorted);
    }
    SortSpec songSort() const
    {
        return m_songSort;
    }
    void setSongSort(const SortSpec &sort);

    /// Search for the text. A text of only white space does the same as clear().
    Q_INVOKABLE void search(const QString &text);
    Q_INVOKABLE void clear();

    /// Change the star of an item in the results, so that the lists show a change at once. An empty text means not starred.
    void setStarredAt(ItemKind kind, const QString &id, const QString &starredAt);
    /// Change the rating of a song in the results.
    void setSongRating(const QString &id, int rating);

Q_SIGNALS:
    void queryChanged();
    void stateChanged();
    void resultsChanged();
    void songSortChanged();

private:
    template<typename T>
    static QVariantList toVariants(const QList<T> &items)
    {
        QVariantList list;
        list.reserve(items.size());
        for (const T &item : items) {
            list.append(QVariant::fromValue(item));
        }
        return list;
    }

    void setState(State state, const QString &errorMessage = {});
    void searchOffline(const QString &query, int run);

    Session *m_session;
    SubsonicClient *m_client = nullptr;
    QString m_query;
    State m_state = Idle;
    QString m_errorMessage;
    SearchResults m_results;
    SortSpec m_songSort;
    int m_run = 0; ///< Changes with each search. The answer of an old search does nothing.
};
} // namespace Araeplay
