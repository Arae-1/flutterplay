// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playqueuemodel.h"

#include "core/queue/shuffle.h"
#include "core/queue/starttrace.h"

#include <QMetaProperty>

#include <algorithm>

namespace Araeplay
{
PlayQueueModel::PlayQueueModel(QObject *parent)
    : QAbstractListModel(parent)
    , m_modes(new PlaybackModes(this))
    , m_isCurrentRole(Qt::UserRole + Song::staticMetaObject.propertyCount())
{
    connect(m_modes, &PlaybackModes::shuffleStyleChanged, this, [this]() {
        if (m_shuffle) {
            rebuildOrder();
        }
    });
}

int PlayQueueModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant PlayQueueModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    if (role == m_isCurrentRole) {
        return index.row() == m_current;
    }
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= Song::staticMetaObject.propertyCount()) {
        return {};
    }
    const Song &song = m_entries.at(index.row()).song;
    return Song::staticMetaObject.property(propertyIndex).readOnGadget(&song);
}

QHash<int, QByteArray> PlayQueueModel::roleNames() const
{
    QHash<int, QByteArray> names;
    for (int i = 0; i < Song::staticMetaObject.propertyCount(); ++i) {
        names.insert(Qt::UserRole + i, Song::staticMetaObject.property(i).name());
    }
    names.insert(m_isCurrentRole, "isCurrent");
    return names;
}

QList<Song> PlayQueueModel::songs() const
{
    QList<Song> result;
    result.reserve(m_entries.size());
    for (const Entry &entry : m_entries) {
        result.append(entry.song);
    }
    return result;
}

Song PlayQueueModel::songAt(int row) const
{
    return row >= 0 && row < count() ? m_entries.at(row).song : Song();
}

void PlayQueueModel::updateSong(const QString &songId, const std::function<void(Song &)> &change)
{
    bool currentChanged = false;
    for (int row = 0; row < count(); ++row) {
        if (m_entries.at(row).song.id == songId) {
            change(m_entries[row].song);
            Q_EMIT dataChanged(index(row), index(row));
            currentChanged = currentChanged || row == m_current;
        }
    }
    if (currentChanged) {
        Q_EMIT currentSongDataChanged();
    }
}

QVariant PlayQueueModel::item(int row) const
{
    return row >= 0 && row < count() ? QVariant::fromValue(m_entries.at(row).song) : QVariant();
}

int PlayQueueModel::rowOfUid(quint64 uid) const
{
    return m_rowsByUid.value(uid, -1);
}

void PlayQueueModel::rebuildRowsByUid()
{
    m_rowsByUid.clear();
    m_rowsByUid.reserve(m_entries.size());
    for (int row = 0; row < count(); ++row) {
        m_rowsByUid.insert(m_entries.at(row).uid, row);
    }
}

quint64 PlayQueueModel::currentUid() const
{
    return m_current >= 0 && m_current < count() ? m_entries.at(m_current).uid : 0;
}

int PlayQueueModel::orderPosition() const
{
    return static_cast<int>(m_order.indexOf(currentUid()));
}

void PlayQueueModel::rebuildOrder()
{
    m_order.clear();
    m_order.reserve(m_entries.size());
    if (!m_shuffle) {
        for (const Entry &entry : std::as_const(m_entries)) {
            m_order.append(entry.uid);
        }
        return;
    }
    // The current entry goes first. The other entries follow in the shuffle style.
    const quint64 current = currentUid();
    QList<quint64> others;
    QList<Song> songs;
    for (const Entry &entry : std::as_const(m_entries)) {
        if (entry.uid != current) {
            others.append(entry.uid);
            songs.append(entry.song);
        }
    }
    if (current != 0) {
        m_order.append(current);
    }
    for (const int index : shuffledOrder(songs, m_modes->shuffleStyle(), m_random)) {
        m_order.append(others.at(index));
    }
}

void PlayQueueModel::announceCurrent(int previousRow, quint64 previousUid, bool songAnnounced)
{
    const quint64 uid = currentUid();
    if (uid != previousUid) {
        const int oldRow = rowOfUid(previousUid);
        if (oldRow >= 0) {
            Q_EMIT dataChanged(index(oldRow), index(oldRow), {m_isCurrentRole});
        }
        if (m_current >= 0) {
            Q_EMIT dataChanged(index(m_current), index(m_current), {m_isCurrentRole});
        }
    }
    if (m_current != previousRow) {
        Q_EMIT currentIndexChanged();
    }
    if (uid != previousUid && !songAnnounced) {
        Q_EMIT currentSongChanged();
    }
}

bool PlayQueueModel::announceSongBeforeViews(quint64 previousUid)
{
    // The views build their rows when the change of the rows ends. On a slow machine this takes long, and the player starts the audio
    // from this signal. So the signal comes first. The listeners read the queue through its own functions and not through the
    // interface of the model, so they see the new entries already.
    if (currentUid() == previousUid) {
        return false;
    }
    Q_EMIT currentSongChanged();
    return true;
}

void PlayQueueModel::setPlayableFilter(PlayableFilter filter)
{
    m_playable = std::move(filter);
    Q_EMIT playableChanged();
}

void PlayQueueModel::refreshPlayable()
{
    Q_EMIT playableChanged();
}

bool PlayQueueModel::isPlayable(int row) const
{
    if (row < 0 || row >= count()) {
        return false;
    }
    return !m_playable || m_playable(m_entries.at(row).song);
}

int PlayQueueModel::nextIndex(int *skipped) const
{
    if (skipped) {
        *skipped = 0;
    }
    const int position = orderPosition();
    if (position < 0) {
        return -1;
    }
    // The walk goes once around the play order at most. It wraps only with the repeat mode "all".
    const int length = static_cast<int>(m_order.size());
    int passed = 0;
    for (int step = 1; step <= length; ++step) {
        int index = position + step;
        if (index >= length) {
            if (m_repeat != RepeatAll) {
                break;
            }
            index -= length;
        }
        const int row = rowOfUid(m_order.at(index));
        if (isPlayable(row)) {
            if (skipped) {
                *skipped = passed;
            }
            return row;
        }
        ++passed;
    }
    return -1;
}

QList<int> PlayQueueModel::upcomingRows() const
{
    QList<int> rows;
    const int position = orderPosition();
    if (position < 0) {
        return rows;
    }
    rows.reserve(m_order.size() - position - 1);
    for (qsizetype i = position + 1; i < m_order.size(); ++i) {
        rows.append(rowOfUid(m_order.at(i)));
    }
    return rows;
}

int PlayQueueModel::previousIndex(int *skipped) const
{
    if (skipped) {
        *skipped = 0;
    }
    const int position = orderPosition();
    if (position < 0) {
        return -1;
    }
    const int length = static_cast<int>(m_order.size());
    int passed = 0;
    for (int step = 1; step <= length; ++step) {
        int index = position - step;
        if (index < 0) {
            if (m_repeat != RepeatAll) {
                break;
            }
            index += length;
        }
        const int row = rowOfUid(m_order.at(index));
        if (isPlayable(row)) {
            if (skipped) {
                *skipped = passed;
            }
            return row;
        }
        ++passed;
    }
    return -1;
}

bool PlayQueueModel::setCurrentIndex(int row)
{
    if (row < 0 || row >= count()) {
        return false;
    }
    if (row == m_current) {
        return true;
    }
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();
    if (m_shuffle) {
        // A song that the user picks plays now. The songs that did not play yet stay in the play order after it.
        const quint64 picked = m_entries.at(row).uid;
        m_order.removeOne(picked);
        m_order.insert(orderPosition() + 1, picked);
    }
    m_current = row;
    announceCurrent(previousRow, previousUid);
    return true;
}

bool PlayQueueModel::goToNext()
{
    const int row = nextIndex();
    return row >= 0 && moveCursor(row);
}

bool PlayQueueModel::goToPrevious()
{
    const int row = previousIndex();
    return row >= 0 && moveCursor(row);
}

bool PlayQueueModel::moveCursor(int row)
{
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();
    m_current = row;
    announceCurrent(previousRow, previousUid);
    return true;
}

void PlayQueueModel::insertEntries(int row, const QList<Song> &songs, bool playNextInOrder)
{
    if (songs.isEmpty()) {
        return;
    }
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();
    const bool wasEmpty = m_entries.isEmpty();
    const int last = row + static_cast<int>(songs.size()) - 1;

    beginInsertRows({}, row, last);
    QList<Entry> added;
    added.reserve(songs.size());
    for (const Song &song : songs) {
        added.append(Entry{m_nextUid++, song});
    }
    for (int i = 0; i < added.size(); ++i) {
        m_entries.insert(row + i, added.at(i));
    }
    rebuildRowsByUid();
    if (wasEmpty) {
        m_current = 0;
    } else if (row <= m_current) {
        m_current += static_cast<int>(songs.size());
    }
    if (wasEmpty || !m_shuffle) {
        rebuildOrder();
    } else {
        // The new songs go into the part of the play order that has not played yet.
        const int firstFree = orderPosition() + 1;
        for (int i = 0; i < added.size(); ++i) {
            const int place = playNextInOrder ? firstFree + i : firstFree + static_cast<int>(m_random.bounded(static_cast<quint32>(m_order.size() - firstFree + 1)));
            m_order.insert(place, added.at(i).uid);
        }
    }
    const bool songAnnounced = announceSongBeforeViews(previousUid);
    endInsertRows();

    Q_EMIT countChanged();
    Q_EMIT contentChanged();
    announceCurrent(previousRow, previousUid, songAnnounced);
    StartTrace::step(StartTrace::Step::QueueChanged, QStringLiteral("insert"));
}

void PlayQueueModel::append(const QList<Song> &songs)
{
    insertEntries(count(), songs, false);
}

void PlayQueueModel::playNext(const QList<Song> &songs)
{
    insertEntries(m_current + 1, songs, true);
}

void PlayQueueModel::replace(const QList<Song> &songs, int startRow)
{
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();
    beginResetModel();
    m_entries.clear();
    m_entries.reserve(songs.size());
    for (const Song &song : songs) {
        m_entries.append(Entry{m_nextUid++, song});
    }
    rebuildRowsByUid();
    if (songs.isEmpty()) {
        m_current = -1;
    } else {
        m_current = startRow >= 0 && startRow < songs.size() ? startRow : 0;
    }
    rebuildOrder();
    const bool songAnnounced = announceSongBeforeViews(previousUid);
    endResetModel();

    Q_EMIT countChanged();
    Q_EMIT contentChanged();
    announceCurrent(previousRow, previousUid, songAnnounced);
    StartTrace::step(StartTrace::Step::QueueChanged, QStringLiteral("replace"));
}

bool PlayQueueModel::removeAt(int row)
{
    if (row < 0 || row >= count()) {
        return false;
    }
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();
    const bool removesCurrent = row == m_current;

    // The song that replaces the current song: the next one in the play order, or else the previous one.
    quint64 replacement = 0;
    if (removesCurrent) {
        const int position = orderPosition();
        if (position + 1 < m_order.size()) {
            replacement = m_order.at(position + 1);
        } else if (position > 0) {
            replacement = m_order.at(position - 1);
        }
    }

    beginRemoveRows({}, row, row);
    m_order.removeOne(m_entries.at(row).uid);
    m_entries.removeAt(row);
    rebuildRowsByUid();
    if (m_entries.isEmpty()) {
        m_current = -1;
    } else if (removesCurrent) {
        m_current = rowOfUid(replacement);
    } else if (row < m_current) {
        --m_current;
    }
    endRemoveRows();

    Q_EMIT countChanged();
    Q_EMIT contentChanged();
    announceCurrent(previousRow, previousUid);
    return true;
}

bool PlayQueueModel::move(int from, int to)
{
    if (from < 0 || from >= count() || to < 0 || to >= count()) {
        return false;
    }
    if (from == to) {
        return true;
    }
    const int previousRow = m_current;
    const quint64 previousUid = currentUid();

    // The destination of beginMoveRows is the row before which the entry goes. Moving down needs one more.
    beginMoveRows({}, from, from, {}, to > from ? to + 1 : to);
    m_entries.move(from, to);
    rebuildRowsByUid();
    m_current = rowOfUid(previousUid);
    if (!m_shuffle) {
        rebuildOrder();
    }
    endMoveRows();

    Q_EMIT contentChanged();
    announceCurrent(previousRow, previousUid);
    return true;
}

void PlayQueueModel::clear()
{
    if (!m_entries.isEmpty()) {
        replace({});
    }
}

void PlayQueueModel::setShuffle(bool shuffle)
{
    if (m_shuffle == shuffle) {
        return;
    }
    m_shuffle = shuffle;
    rebuildOrder();
    Q_EMIT shuffleChanged();
}

void PlayQueueModel::setRepeat(RepeatMode repeat)
{
    if (m_repeat != repeat) {
        m_repeat = repeat;
        Q_EMIT repeatChanged();
    }
}
} // namespace Araeplay
