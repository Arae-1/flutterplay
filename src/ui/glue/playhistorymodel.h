// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/playhistorystore.h"
#include "core/library/sortspec.h"
#include "ui/glue/session.h"

#include <QAbstractListModel>
#include <QPointer>
#include <QVariantList>

namespace Araeplay
{
/// The list of the plays of the user for the page "History" (see PlayHistoryStore). One row for each play.
///
/// The roles are the property names of Song (see records.h) and three more: "playedAt" (the time of the play in milliseconds since 1 January 1970),
/// "dayKey" (the local date of the play as "yyyy-MM-dd", for the day headings), and "entryId". A row shows the song of the library cache when the
/// cache has it (so a star or a name that changed shows), and else the copy that the history made at the play. So the list shows in offline mode and
/// shows a song that the server removed.
///
/// The model reads the whole list (at most PlayHistoryStore::kMaxEntries rows) in the order of "sort". It reads again when the library changes (a new play,
/// a star, a sync). A change of the rows that leaves the plays as they are changes the data of the rows and does not reset the view.
/// The session must outlive the model.
class PlayHistoryModel : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::Session *session READ session WRITE setSession NOTIFY sessionChanged)
    /// The order of the rows. An empty field gives the default: the newest play first (see sortspec.h, the context "history").
    Q_PROPERTY(Araeplay::SortSpec sort READ sort WRITE setSort NOTIFY sortChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    /// True when the model has read the history once.
    Q_PROPERTY(bool loaded READ isLoaded NOTIFY loadedChanged)
    /// True while the rows are in the order of the time. Then the page groups them by day.
    Q_PROPERTY(bool grouped READ isGrouped NOTIFY sortChanged)

public:
    explicit PlayHistoryModel(QObject *parent = nullptr);

    Session *session() const
    {
        return m_session;
    }
    void setSession(Session *session);
    SortSpec sort() const
    {
        return m_sort;
    }
    void setSort(const SortSpec &sort);
    int count() const
    {
        return int(m_entries.size());
    }
    bool isLoaded() const
    {
        return m_loaded;
    }
    bool isGrouped() const
    {
        return effectiveSort(SortContext::History, m_sort).field == SortField::Time;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// The song of a row as a Song value. Invalid for a wrong row.
    Q_INVOKABLE QVariant item(int row) const;
    /// The songs of all rows, in the order of the rows. For Playback::playSongList().
    Q_INVOKABLE QVariantList songs() const;
    /// Remove all plays.
    Q_INVOKABLE void clear();
    /// The text of a day heading: "Today", "Yesterday", or the date. "dayKey" is the role of the same name.
    Q_INVOKABLE static QString dayLabel(const QString &dayKey);

Q_SIGNALS:
    void sessionChanged();
    void sortChanged();
    void countChanged();
    void loadedChanged();

private:
    /// Read the rows again and show them when they differ.
    void reload();
    void setEntries(const QList<PlayHistoryEntry> &entries);

    QPointer<Session> m_session;
    SortSpec m_sort;
    QList<PlayHistoryEntry> m_entries;
    bool m_loaded = false;
    int m_generation = 0; ///< Changes with each reload and each new session. The answer of an older read is dropped.
};
} // namespace Araeplay
