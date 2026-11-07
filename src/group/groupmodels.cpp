// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupmodels.h"

namespace Araeplay
{
void GroupQueueModel::setState(const GroupState &state)
{
    if (m_items == state.queue && m_currentItemId == state.currentItemId && m_upcomingItemId == state.upcomingItemId) {
        return;
    }
    beginResetModel();
    m_items = state.queue;
    m_currentItemId = state.currentItemId;
    m_upcomingItemId = state.upcomingItemId;
    endResetModel();
}

int GroupQueueModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_items.size());
}

QVariant GroupQueueModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_items.size()) {
        return {};
    }
    const QueueItem &item = m_items.at(index.row());
    switch (role) {
    case ItemIdRole:
        return item.itemId;
    case SongIdRole:
        return item.song.songId;
    case TitleRole:
        return item.song.title;
    case ArtistRole:
        return item.song.artist;
    case AlbumRole:
        return item.song.album;
    case AddedByRole:
        return item.addedBy;
    case IsCurrentRole:
        return item.itemId == m_currentItemId;
    case IsUpcomingRole:
        return item.itemId == m_upcomingItemId;
    case DurationMsRole:
        return item.song.durationMs;
    default:
        return {};
    }
}

quint64 GroupQueueModel::itemIdAt(int row) const
{
    return row >= 0 && row < m_items.size() ? m_items.at(row).itemId : 0;
}

QHash<int, QByteArray> GroupQueueModel::roleNames() const
{
    return {{ItemIdRole, "itemId"},   {SongIdRole, "songId"},       {TitleRole, "title"},
            {ArtistRole, "artist"},   {AlbumRole, "album"},         {AddedByRole, "addedBy"},
            {IsCurrentRole, "isCurrent"}, {IsUpcomingRole, "isUpcoming"}, {DurationMsRole, "durationMs"}};
}

void GroupMembersModel::setState(const GroupState &state, quint32 selfId)
{
    if (m_members == state.members && m_selfId == selfId) {
        return;
    }
    beginResetModel();
    m_members = state.members;
    m_selfId = selfId;
    endResetModel();
}

int GroupMembersModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_members.size());
}

QVariant GroupMembersModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_members.size()) {
        return {};
    }
    const MemberInfo &member = m_members.at(index.row());
    switch (role) {
    case MemberIdRole:
        return member.memberId;
    case NameRole:
        return member.name;
    case IsHostRole:
        return member.memberId == hostMemberId;
    case IsSelfRole:
        return member.memberId == m_selfId;
    default:
        return {};
    }
}

QHash<int, QByteArray> GroupMembersModel::roleNames() const
{
    return {{MemberIdRole, "memberId"}, {NameRole, "name"}, {IsHostRole, "isHost"}, {IsSelfRole, "isSelf"}};
}

void GroupSuggestionsModel::setState(const GroupState &state, quint32 selfId)
{
    if (m_suggestions == state.suggestions && m_selfId == selfId) {
        return;
    }
    beginResetModel();
    m_suggestions = state.suggestions;
    m_selfId = selfId;
    endResetModel();
}

int GroupSuggestionsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_suggestions.size());
}

QVariant GroupSuggestionsModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_suggestions.size()) {
        return {};
    }
    const Suggestion &suggestion = m_suggestions.at(index.row());
    switch (role) {
    case SuggestionIdRole:
        return suggestion.suggestionId;
    case MemberNameRole:
        return suggestion.memberName;
    case SongIdRole:
        return suggestion.song.songId;
    case TitleRole:
        return suggestion.song.title;
    case ArtistRole:
        return suggestion.song.artist;
    case AlbumRole:
        return suggestion.song.album;
    case IsOwnRole:
        return suggestion.memberId == m_selfId;
    default:
        return {};
    }
}

QHash<int, QByteArray> GroupSuggestionsModel::roleNames() const
{
    return {{SuggestionIdRole, "suggestionId"}, {MemberNameRole, "memberName"}, {SongIdRole, "songId"}, {TitleRole, "title"},
            {ArtistRole, "artist"},             {AlbumRole, "album"},           {IsOwnRole, "isOwn"}};
}
} // namespace Araeplay
