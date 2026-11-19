// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/playhistorymodel.h"

#include "core/library/libraryservice.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QHash>
#include <QLocale>

namespace Araeplay
{
namespace
{
/// The roles after the properties of Song.
enum ExtraRole {
    PlayedAt,
    DayKey,
    EntryId,
    ExtraRoleCount,
};

const QStringList kExtraRoleNames{QStringLiteral("playedAt"), QStringLiteral("dayKey"), QStringLiteral("entryId")};

int firstExtraRole()
{
    return Qt::UserRole + Song::staticMetaObject.propertyCount();
}

QString dayKeyOf(qint64 playedAtMs)
{
    return QDateTime::fromMSecsSinceEpoch(playedAtMs).date().toString(Qt::ISODate);
}

/// Read the plays in an order. The song of a row is the song of the library cache when the cache has it.
QList<PlayHistoryEntry> readEntries(LibraryStore &store, const SortSpec &sort)
{
    QList<PlayHistoryEntry> entries = PlayHistoryStore(store).entries(sort);
    QStringList ids;
    for (const PlayHistoryEntry &entry : std::as_const(entries)) {
        ids.append(entry.song.id);
    }
    ids.removeDuplicates();
    QHash<QString, Song> known;
    for (const Song &song : store.songsByIds(ids)) {
        known.insert(song.id, song);
    }
    for (PlayHistoryEntry &entry : entries) {
        const auto it = known.constFind(entry.song.id);
        if (it != known.cend()) {
            entry.song = *it;
        }
    }
    return entries;
}

/// True when two lists hold the same plays in the same order. The data of the songs may differ.
bool samePlays(const QList<PlayHistoryEntry> &a, const QList<PlayHistoryEntry> &b)
{
    if (a.size() != b.size()) {
        return false;
    }
    for (qsizetype i = 0; i < a.size(); ++i) {
        if (a.at(i).id != b.at(i).id) {
            return false;
        }
    }
    return true;
}
} // namespace

PlayHistoryModel::PlayHistoryModel(QObject *parent)
    : QAbstractListModel(parent)
{
}

void PlayHistoryModel::setSession(Session *session)
{
    if (m_session == session) {
        return;
    }
    if (m_session) {
        disconnect(m_session, nullptr, this, nullptr);
    }
    m_session = session;
    if (m_session) {
        // The history belongs to one server. A new server (a new library cache) has its own history.
        connect(m_session, &Session::libraryChanged, this, [this]() {
            // The library service of the new server tells about its changes.
            if (LibraryService *library = m_session->library()) {
                connect(library, &LibraryService::libraryChanged, this, &PlayHistoryModel::reload, Qt::UniqueConnection);
            }
            reload();
        });
        if (LibraryService *library = m_session->library()) {
            connect(library, &LibraryService::libraryChanged, this, &PlayHistoryModel::reload, Qt::UniqueConnection);
        }
    }
    Q_EMIT sessionChanged();
    reload();
}

void PlayHistoryModel::setSort(const SortSpec &sort)
{
    if (m_sort == sort) {
        return;
    }
    m_sort = sort;
    Q_EMIT sortChanged();
    reload();
}

void PlayHistoryModel::setEntries(const QList<PlayHistoryEntry> &entries)
{
    const int before = count();
    if (samePlays(m_entries, entries)) {
        // The same plays in the same order. Only the data of a song changed, for example a star.
        m_entries = entries;
        if (!m_entries.isEmpty()) {
            Q_EMIT dataChanged(index(0), index(int(m_entries.size()) - 1));
        }
    } else {
        beginResetModel();
        m_entries = entries;
        endResetModel();
    }
    if (before != count()) {
        Q_EMIT countChanged();
    }
}

void PlayHistoryModel::reload()
{
    const int generation = ++m_generation;
    LibraryService *library = m_session ? m_session->library() : nullptr;
    if (!library) {
        setEntries({});
        if (m_loaded) {
            m_loaded = false;
            Q_EMIT loadedChanged();
        }
        return;
    }
    // An empty field, or a field that the history does not offer, gives the newest play first.
    const SortSpec sort = effectiveSort(SortContext::History, m_sort);
    library->run<QList<PlayHistoryEntry>>(
        [sort](LibraryStore &store) {
            return readEntries(store, sort);
        },
        this,
        [this, generation](QList<PlayHistoryEntry> entries) {
            if (generation != m_generation) {
                return;
            }
            setEntries(entries);
            if (!m_loaded) {
                m_loaded = true;
                Q_EMIT loadedChanged();
            }
        });
}

void PlayHistoryModel::clear()
{
    LibraryService *library = m_session ? m_session->library() : nullptr;
    if (!library) {
        return;
    }
    library->run<bool>(
        [](LibraryStore &store) {
            return PlayHistoryStore(store).clear();
        },
        this,
        [library](bool) {
            library->notifyChanged();
        });
}

QString PlayHistoryModel::dayLabel(const QString &dayKey)
{
    const QDate date = QDate::fromString(dayKey, Qt::ISODate);
    const QDate today = QDate::currentDate();
    if (!date.isValid()) {
        return dayKey;
    }
    if (date == today) {
        return i18nc("@title:group day of the history", "Today");
    }
    if (date == today.addDays(-1)) {
        return i18nc("@title:group day of the history", "Yesterday");
    }
    return QLocale().toString(date, QLocale::LongFormat);
}

int PlayHistoryModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_entries.size());
}

QVariant PlayHistoryModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const PlayHistoryEntry &entry = m_entries.at(index.row());
    const int extra = role - firstExtraRole();
    if (extra >= 0 && extra < ExtraRoleCount) {
        switch (extra) {
        case PlayedAt:
            return entry.playedAtMs;
        case DayKey:
            return dayKeyOf(entry.playedAtMs);
        case EntryId:
            return entry.id;
        }
    }
    const QMetaObject &type = Song::staticMetaObject;
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= type.propertyCount()) {
        return {};
    }
    return type.property(propertyIndex).readOnGadget(&entry.song);
}

QHash<int, QByteArray> PlayHistoryModel::roleNames() const
{
    QHash<int, QByteArray> names;
    const QMetaObject &type = Song::staticMetaObject;
    for (int i = 0; i < type.propertyCount(); ++i) {
        names.insert(Qt::UserRole + i, type.property(i).name());
    }
    for (int i = 0; i < kExtraRoleNames.size(); ++i) {
        names.insert(firstExtraRole() + i, kExtraRoleNames.at(i).toUtf8());
    }
    return names;
}

QVariant PlayHistoryModel::item(int row) const
{
    return row >= 0 && row < m_entries.size() ? QVariant::fromValue(m_entries.at(row).song) : QVariant();
}

QVariantList PlayHistoryModel::songs() const
{
    QVariantList songs;
    songs.reserve(m_entries.size());
    for (const PlayHistoryEntry &entry : m_entries) {
        songs.append(QVariant::fromValue(entry.song));
    }
    return songs;
}
} // namespace Araeplay
