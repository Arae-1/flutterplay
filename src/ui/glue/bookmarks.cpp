// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/bookmarks.h"

#include "core/api/subsonicclient.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "group/groupplayback.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <algorithm>

namespace Araeplay
{
namespace
{
/// The roles after the properties of Song.
enum ExtraRole {
    Entry,
    PositionMs,
    Comment,
    Username,
    CreatedAt,
    ChangedAt,
    ExtraRoleCount,
};

const QStringList kExtraRoleNames{
    QStringLiteral("entry"),
    QStringLiteral("positionMs"),
    QStringLiteral("comment"),
    QStringLiteral("username"),
    QStringLiteral("createdAt"),
    QStringLiteral("changedAt"),
};

int firstExtraRole()
{
    return Qt::UserRole + Song::staticMetaObject.propertyCount();
}
} // namespace

Bookmarks::Bookmarks(Session *session, Playback *playback, QObject *parent)
    : QAbstractListModel(parent)
    , m_session(session)
    , m_playback(playback)
{
    connect(m_session, &Session::stateChanged, this, &Bookmarks::handleSessionChange);
    connect(m_session, &Session::libraryChanged, this, &Bookmarks::handleSessionChange);
    connect(m_session, &Session::syncFinished, this, [this]() {
        if (m_session->state() == Session::Ready && !m_session->offlineMode()->isOffline()) {
            refresh();
        }
    });
    connect(m_session->offlineMode(), &OfflineMode::stateChanged, this, [this]() {
        if (!m_session->offlineMode()->isOffline() && m_session->state() == Session::Ready && !m_loaded && !m_loading) {
            refresh();
        }
    });
    handleSessionChange();
}

Bookmarks::~Bookmarks() = default;

void Bookmarks::handleSessionChange()
{
    SubsonicClient *client = m_session->state() == Session::Ready ? m_session->subsonic() : nullptr;
    if (!client) {
        clear();
        return;
    }
    if (client != m_client) {
        clear();
        m_client = client;
        if (!m_session->offlineMode()->isOffline()) {
            refresh();
        }
    }
}

void Bookmarks::clear()
{
    ++m_generation;
    m_client = nullptr;
    setLoading(false);
    setLoaded(false);
    setError({});
    setBookmarks({});
}

void Bookmarks::setBookmarks(const QList<Bookmark> &bookmarks)
{
    const int before = count();
    beginResetModel();
    m_bookmarks = bookmarks;
    endResetModel();
    if (before != count()) {
        Q_EMIT countChanged();
    }
}

void Bookmarks::setLoading(bool loading)
{
    if (m_loading != loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void Bookmarks::setLoaded(bool loaded)
{
    if (m_loaded != loaded) {
        m_loaded = loaded;
        Q_EMIT loadedChanged();
    }
}

void Bookmarks::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void Bookmarks::refresh()
{
    SubsonicClient *client = m_session->subsonic();
    if (!client || m_session->state() != Session::Ready || m_session->offlineMode()->isOffline()) {
        return;
    }
    const quint64 generation = ++m_generation;
    setLoading(true);
    setError({});
    client->getBookmarks(this, [this, client, generation](ApiResult<QList<Bookmark>> result) {
        if (generation != m_generation || client != m_session->subsonic()) {
            return;
        }
        setLoading(false);
        if (!result.ok()) {
            const QString text = m_session->describe(result.error());
            setError(text);
            Q_EMIT errorOccurred(text);
            return;
        }
        setBookmarks(result.value());
        setLoaded(true);
    });
}

void Bookmarks::createBookmark(const QString &songId, qint64 positionMs, const QString &comment)
{
    if (songId.isEmpty() || !m_session || m_session->state() != Session::Ready) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        return;
    }
    const qint64 clampedPosition = std::max<qint64>(0, positionMs);
    const QString trimmedComment = comment.trimmed();
    client->createBookmark(songId, clampedPosition, trimmedComment, this, [this, client, songId](ApiResult<Nothing> result) {
        if (client != m_session->subsonic()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        Q_EMIT bookmarkCreated(songId);
        Q_EMIT message(i18nc("@info", "Bookmark saved."));
        refresh();
    });
}

void Bookmarks::bookmarkCurrent(const QString &comment)
{
    if (!m_playback || !m_playback->controller() || !m_playback->controller()->hasSong()) {
        return;
    }
    const Song song = m_playback->queue()->currentSong();
    if (song.id.isEmpty() || song.isRadio()) {
        return;
    }
    createBookmark(song.id, m_playback->controller()->positionMs(), comment);
}

void Bookmarks::deleteBookmark(const QString &songId)
{
    if (songId.isEmpty() || !m_session || m_session->state() != Session::Ready) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        return;
    }
    client->deleteBookmark(songId, this, [this, client, songId](ApiResult<Nothing> result) {
        if (client != m_session->subsonic()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        for (int row = static_cast<int>(m_bookmarks.size()) - 1; row >= 0; --row) {
            if (m_bookmarks.at(row).entry.id == songId) {
                beginRemoveRows({}, row, row);
                m_bookmarks.removeAt(row);
                endRemoveRows();
                Q_EMIT countChanged();
            }
        }
        Q_EMIT bookmarkDeleted(songId);
        Q_EMIT message(i18nc("@info", "Bookmark deleted."));
    });
}

void Bookmarks::playBookmark(int row)
{
    if (row < 0 || row >= m_bookmarks.size() || !m_playback || !m_playback->controller()) {
        return;
    }
    if (m_playback->group() && m_playback->group()->inGroup() && !m_playback->group()->canControl()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "The host controls the queue of this group."));
        return;
    }
    const Bookmark &bookmark = m_bookmarks.at(row);
    if (bookmark.entry.id.isEmpty()) {
        return;
    }
    PlaybackController *controller = m_playback->controller();
    const bool isCurrent = controller->hasSong() && m_playback->queue()->currentSong().id == bookmark.entry.id;
    if (isCurrent) {
        controller->seek(bookmark.positionMs);
        if (!controller->isPlaying()) {
            controller->play();
        }
        return;
    }
    m_playback->playSong(QVariant::fromValue(bookmark.entry));
    if (bookmark.positionMs > 0) {
        controller->seek(bookmark.positionMs);
    }
}

int Bookmarks::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_bookmarks.size());
}

QVariant Bookmarks::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const Bookmark &bookmark = m_bookmarks.at(index.row());
    const int extra = role - firstExtraRole();
    if (extra >= 0 && extra < ExtraRoleCount) {
        switch (extra) {
        case Entry:
            return QVariant::fromValue(bookmark.entry);
        case PositionMs:
            return bookmark.positionMs;
        case Comment:
            return bookmark.comment;
        case Username:
            return bookmark.username;
        case CreatedAt:
            return bookmark.createdAt;
        case ChangedAt:
            return bookmark.changedAt;
        }
    }
    const QMetaObject &type = Song::staticMetaObject;
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= type.propertyCount()) {
        return {};
    }
    return type.property(propertyIndex).readOnGadget(&bookmark.entry);
}

QHash<int, QByteArray> Bookmarks::roleNames() const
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

QVariant Bookmarks::item(int row) const
{
    return row >= 0 && row < m_bookmarks.size() ? QVariant::fromValue(m_bookmarks.at(row).entry) : QVariant();
}
} // namespace Araeplay
