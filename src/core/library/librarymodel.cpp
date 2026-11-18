// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarymodel.h"

#include "core/api/records.h"

#include <QMetaProperty>

namespace Araeplay
{
namespace
{
struct EntityName {
    const char *name;
    LibraryEntity entity;
    const QMetaObject *recordType;
};

const EntityName kEntities[] = {
    {"album", LibraryEntity::Album, &Album::staticMetaObject},
    {"artist", LibraryEntity::Artist, &Artist::staticMetaObject},
    {"song", LibraryEntity::Song, &Song::staticMetaObject},
    {"genre", LibraryEntity::Genre, &Genre::staticMetaObject},
    {"playlist", LibraryEntity::Playlist, &Playlist::staticMetaObject},
};

const EntityName &entityInfo(LibraryEntity entity)
{
    for (const EntityName &info : kEntities) {
        if (info.entity == entity) {
            return info;
        }
    }
    return kEntities[0];
}
} // namespace

LibraryModel::LibraryModel(QObject *parent)
    : QAbstractListModel(parent)
{
    updateRoles();
}

void LibraryModel::updateRoles()
{
    m_recordType = entityInfo(m_query.entity).recordType;
    m_roleNames.clear();
    // The first property of a QObject-less gadget is the first own property. The role number is the property index.
    for (int i = 0; i < m_recordType->propertyCount(); ++i) {
        m_roleNames.insert(Qt::UserRole + i, m_recordType->property(i).name());
    }
}

void LibraryModel::setLibrary(LibraryService *library)
{
    if (m_library == library) {
        return;
    }
    if (m_library) {
        disconnect(m_library, nullptr, this, nullptr);
    }
    m_library = library;
    if (m_library) {
        connect(m_library, &LibraryService::libraryChanged, this, &LibraryModel::refresh);
    }
    reset();
    Q_EMIT libraryServiceChanged();
}

QString LibraryModel::entity() const
{
    return QLatin1String(entityInfo(m_query.entity).name);
}

void LibraryModel::setEntity(const QString &name)
{
    LibraryEntity entity = LibraryEntity::Album;
    for (const EntityName &info : kEntities) {
        if (name == QLatin1String(info.name)) {
            entity = info.entity;
        }
    }
    if (entity == m_query.entity) {
        return;
    }
    beginResetModel();
    m_query.entity = entity;
    updateRoles();
    m_rows.clear();
    m_total = -1;
    ++m_generation;
    setPending(false);
    endResetModel();
    Q_EMIT entityChanged();
    Q_EMIT totalCountChanged();
}

template<typename T>
bool LibraryModel::changeQuery(T LibraryQuery::*member, const T &value)
{
    if (m_query.*member == value) {
        return false;
    }
    m_query.*member = value;
    reset();
    return true;
}

void LibraryModel::setSort(const SortSpec &sort)
{
    if (changeQuery(&LibraryQuery::sort, sort)) {
        Q_EMIT sortChanged();
    }
}

void LibraryModel::setAlbumId(const QString &albumId)
{
    if (changeQuery(&LibraryQuery::albumId, albumId)) {
        Q_EMIT albumIdChanged();
    }
}

void LibraryModel::setArtistId(const QString &artistId)
{
    if (changeQuery(&LibraryQuery::artistId, artistId)) {
        Q_EMIT artistIdChanged();
    }
}

void LibraryModel::setGenre(const QString &genre)
{
    if (changeQuery(&LibraryQuery::genre, genre)) {
        Q_EMIT genreChanged();
    }
}

void LibraryModel::setPlaylistId(const QString &playlistId)
{
    if (changeQuery(&LibraryQuery::playlistId, playlistId)) {
        Q_EMIT playlistIdChanged();
        Q_EMIT filterChanged();
    }
}

void LibraryModel::setPlaylistOwner(const QString &playlistOwner)
{
    if (changeQuery(&LibraryQuery::playlistOwner, playlistOwner)) {
        Q_EMIT playlistOwnerChanged();
        Q_EMIT filterChanged();
    }
}

void LibraryModel::setSharedPlaylistsOnly(bool sharedPlaylistsOnly)
{
    if (changeQuery(&LibraryQuery::sharedPlaylistsOnly, sharedPlaylistsOnly)) {
        Q_EMIT sharedPlaylistsOnlyChanged();
        Q_EMIT filterChanged();
    }
}

void LibraryModel::setStarredOnly(bool starredOnly)
{
    if (changeQuery(&LibraryQuery::starredOnly, starredOnly)) {
        Q_EMIT starredOnlyChanged();
        Q_EMIT filterChanged();
    }
}

void LibraryModel::setPlayableOnly(bool playableOnly)
{
    if (changeQuery(&LibraryQuery::playableOnly, playableOnly)) {
        Q_EMIT playableOnlyChanged();
        Q_EMIT filterChanged();
    }
}

void LibraryModel::setPending(bool pending)
{
    if (m_pending != pending) {
        m_pending = pending;
        Q_EMIT loadingChanged();
    }
}

void LibraryModel::setTotal(int total)
{
    if (m_total != total) {
        m_total = total;
        Q_EMIT totalCountChanged();
    }
}

void LibraryModel::reset()
{
    beginResetModel();
    m_rows.clear();
    ++m_generation;
    setPending(false);
    endResetModel();
    setTotal(-1);
}

int LibraryModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_rows.size());
}

QVariant LibraryModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= m_recordType->propertyCount()) {
        return {};
    }
    const QVariant &row = m_rows.at(index.row());
    return m_recordType->property(propertyIndex).readOnGadget(row.constData());
}

QHash<int, QByteArray> LibraryModel::roleNames() const
{
    return m_roleNames;
}

QVariant LibraryModel::item(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_rows.at(row) : QVariant();
}

bool LibraryModel::canFetchMore(const QModelIndex &parent) const
{
    return !parent.isValid() && m_library && !m_pending && (m_total < 0 || m_rows.size() < m_total);
}

void LibraryModel::requestPage(int offset, int limit, std::function<void(Page)> done)
{
    const LibraryQuery query = m_query;
    m_library->run<Page>(
        [query, offset, limit](LibraryStore &store) {
            Page page;
            page.rows = store.fetch(query, offset, limit);
            page.total = store.count(query);
            return page;
        },
        this,
        std::move(done));
}

void LibraryModel::fetchMore(const QModelIndex &parent)
{
    if (!canFetchMore(parent)) {
        return;
    }
    const int generation = m_generation;
    setPending(true);
    requestPage(static_cast<int>(m_rows.size()), kPageSize, [this, generation](Page page) {
        if (generation != m_generation) {
            return;
        }
        // The model stays pending until the rows are in. A view that calls canFetchMore while the rows
        // are inserted must not start a second request for the same rows.
        // An empty page ends the list, also when the total says more. The cache changed meanwhile.
        setTotal(page.rows.isEmpty() ? static_cast<int>(m_rows.size()) : page.total);
        if (!page.rows.isEmpty()) {
            const int first = static_cast<int>(m_rows.size());
            beginInsertRows({}, first, first + static_cast<int>(page.rows.size()) - 1);
            m_rows.append(page.rows);
            endInsertRows();
        }
        setPending(false);
    });
}

QString LibraryModel::identityOf(const QVariant &row)
{
    const QMetaObject *type = row.metaType().metaObject();
    for (const char *name : {"id", "name"}) {
        const int index = type->indexOfProperty(name);
        if (index >= 0) {
            return type->property(index).readOnGadget(row.constData()).toString();
        }
    }
    return {};
}

void LibraryModel::refresh()
{
    if (!m_library) {
        return;
    }
    const int generation = ++m_generation;
    const int limit = qMax<int>(kPageSize, static_cast<int>(m_rows.size()));
    setPending(true);
    requestPage(0, limit, [this, generation](Page page) {
        if (generation != m_generation) {
            return;
        }
        setPending(false);

        bool sameRows = page.rows.size() == m_rows.size();
        for (qsizetype i = 0; sameRows && i < page.rows.size(); ++i) {
            sameRows = identityOf(page.rows.at(i)) == identityOf(m_rows.at(i));
        }
        if (sameRows) {
            m_rows = page.rows;
            if (!m_rows.isEmpty()) {
                Q_EMIT dataChanged(index(0), index(static_cast<int>(m_rows.size()) - 1));
            }
        } else {
            beginResetModel();
            m_rows = page.rows;
            endResetModel();
        }
        setTotal(page.total);
    });
}
} // namespace Araeplay
