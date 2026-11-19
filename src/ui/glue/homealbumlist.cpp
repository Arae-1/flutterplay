// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/homealbumlist.h"

#include "core/api/subsonicclient.h"
#include "core/library/homeliststore.h"
#include "core/library/libraryservice.h"
#include "ui/glue/session.h"

#include <QDateTime>
#include <QSet>

#include <limits>

namespace Araeplay
{
namespace
{
constexpr qint64 kSecond = 1000;
constexpr qint64 kMinute = 60 * kSecond;

/// The cached list, and in offline mode only the albums that are ready offline.
HomeList readList(LibraryStore &store, const QString &kind, bool offline)
{
    HomeList list = HomeListStore(store).load(kind);
    if (!offline || list.albums.isEmpty()) {
        return list;
    }
    LibraryQuery query;
    query.entity = LibraryEntity::Album;
    query.playableOnly = true;
    QSet<QString> ready;
    for (const QVariant &row : store.fetch(query, 0, std::numeric_limits<int>::max())) {
        ready.insert(row.value<Album>().id);
    }
    list.albums.removeIf([&ready](const Album &album) {
        return !ready.contains(album.id);
    });
    return list;
}
} // namespace

HomeAlbumList::HomeAlbumList(QObject *parent)
    : QAbstractListModel(parent)
{
}

QStringList HomeAlbumList::kinds()
{
    return {QStringLiteral("recent"), QStringLiteral("frequent"), QStringLiteral("newest"), QStringLiteral("random")};
}

qint64 HomeAlbumList::lifetimeMs(const QString &kind)
{
    // The plays change while the user listens. New albums come with a scan. The random list changes only when the user asks.
    if (kind == QLatin1String("random")) {
        return 30 * kMinute;
    }
    if (kind == QLatin1String("newest")) {
        return 5 * kMinute;
    }
    return kMinute;
}

void HomeAlbumList::setSession(Session *session)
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
        // The lists belong to one server.
        connect(m_session, &Session::libraryChanged, this, &HomeAlbumList::load);
        // A change of the offline mode changes what the page shows, and the way back to online mode may find an old list.
        connect(m_session->offlineMode(), &OfflineMode::stateChanged, this, &HomeAlbumList::load);
    }
    Q_EMIT sessionChanged();
    load();
}

void HomeAlbumList::setKind(const QString &kind)
{
    if (m_kind == kind) {
        return;
    }
    m_kind = kind;
    Q_EMIT kindChanged();
    load();
}

bool HomeAlbumList::isOffline() const
{
    return m_session && m_session->offlineMode()->isOffline();
}

void HomeAlbumList::setLoading(bool loading)
{
    if (m_loading != loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void HomeAlbumList::setLoaded(bool loaded)
{
    if (m_loaded != loaded) {
        m_loaded = loaded;
        Q_EMIT loadedChanged();
    }
}

void HomeAlbumList::setAlbums(const QList<Album> &albums)
{
    const int before = count();
    beginResetModel();
    m_albums = albums;
    endResetModel();
    if (before != count()) {
        Q_EMIT countChanged();
    }
}

void HomeAlbumList::load()
{
    ++m_generation;
    setLoading(false);
    LibraryService *library = m_session ? m_session->library() : nullptr;
    if (!library || m_kind.isEmpty()) {
        m_fetchedAtMs = 0;
        setAlbums({});
        setLoaded(false);
        return;
    }
    const int generation = m_generation;
    const QString kind = m_kind;
    const bool offline = isOffline();
    library->run<HomeList>(
        [kind, offline](LibraryStore &store) {
            return readList(store, kind, offline);
        },
        this,
        [this, generation](HomeList list) {
            if (generation != m_generation) {
                return;
            }
            m_fetchedAtMs = list.fetchedAtMs;
            setAlbums(list.albums);
            setLoaded(true);
            fetch(false);
        });
}

void HomeAlbumList::refresh()
{
    fetch(true);
}

void HomeAlbumList::fetch(bool force)
{
    SubsonicClient *client = m_session ? m_session->subsonic() : nullptr;
    // Offline mode sends no request. The transport would refuse it, but the model does not ask.
    if (!client || isOffline() || m_kind.isEmpty() || m_loading) {
        return;
    }
    if (!force && m_fetchedAtMs > 0 && QDateTime::currentMSecsSinceEpoch() - m_fetchedAtMs < lifetimeMs(m_kind)) {
        return;
    }
    const int generation = ++m_generation;
    const QString kind = m_kind;
    setLoading(true);
    client->getAlbumList(kind, kSize, 0, this, [this, generation, kind](ApiResult<QList<Album>> result) {
        if (generation != m_generation) {
            return;
        }
        setLoading(false);
        if (!result.ok()) {
            return;
        }
        const QList<Album> albums = result.value();
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        m_fetchedAtMs = now;
        setAlbums(albums);
        if (LibraryService *library = m_session->library()) {
            library->run<bool>(
                [kind, albums, now](LibraryStore &store) {
                    return HomeListStore(store).save(kind, albums, now);
                },
                this,
                [](bool) {});
        }
    });
}

int HomeAlbumList::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_albums.size());
}

QVariant HomeAlbumList::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const QMetaObject &type = Album::staticMetaObject;
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= type.propertyCount()) {
        return {};
    }
    return type.property(propertyIndex).readOnGadget(&m_albums.at(index.row()));
}

QHash<int, QByteArray> HomeAlbumList::roleNames() const
{
    QHash<int, QByteArray> names;
    const QMetaObject &type = Album::staticMetaObject;
    for (int i = 0; i < type.propertyCount(); ++i) {
        names.insert(Qt::UserRole + i, type.property(i).name());
    }
    return names;
}

QVariant HomeAlbumList::item(int row) const
{
    return row >= 0 && row < m_albums.size() ? QVariant::fromValue(m_albums.at(row)) : QVariant();
}
} // namespace Araeplay
