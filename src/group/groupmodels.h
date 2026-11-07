// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionstate.h"

#include <QAbstractListModel>

namespace Araeplay
{
/// The queue of the group session as a list model. The model shows the state that GroupPlayback gives with setState().
class GroupQueueModel : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        ItemIdRole = Qt::UserRole + 1,
        SongIdRole,
        TitleRole,
        ArtistRole,
        AlbumRole,
        AddedByRole,
        IsCurrentRole,
        IsUpcomingRole,
        DurationMsRole,
    };

    using QAbstractListModel::QAbstractListModel;

    /// Show a state. The model resets when the rows, the current item, or the upcoming item changed.
    void setState(const GroupState &state);

    /// The item id of a row, or 0 when the row does not exist.
    Q_INVOKABLE quint64 itemIdAt(int row) const;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

private:
    QList<QueueItem> m_items;
    quint64 m_currentItemId = 0;
    quint64 m_upcomingItemId = 0;
};

/// The members of the group session as a list model. The host is the first row.
class GroupMembersModel : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        MemberIdRole = Qt::UserRole + 1,
        NameRole,
        IsHostRole,
        IsSelfRole,
    };

    using QAbstractListModel::QAbstractListModel;

    /// @param selfId the member id of this device
    void setState(const GroupState &state, quint32 selfId);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

private:
    QList<MemberInfo> m_members;
    quint32 m_selfId = 0;
};

/// The open suggestions of the group session as a list model.
class GroupSuggestionsModel : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        SuggestionIdRole = Qt::UserRole + 1,
        MemberNameRole,
        SongIdRole,
        TitleRole,
        ArtistRole,
        AlbumRole,
        IsOwnRole,
    };

    using QAbstractListModel::QAbstractListModel;

    void setState(const GroupState &state, quint32 selfId);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

private:
    QList<Suggestion> m_suggestions;
    quint32 m_selfId = 0;
};
} // namespace Araeplay
