// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QHash>
#include <QMetaObject>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>

namespace Araeplay
{
class LibraryService;
class Playback;
class Session;

/// The playlists of the server and the actions that change them.
///
/// The object keeps a snapshot of the playlists from the library cache. It splits them into playlists of the active user
/// and playlists that other users share.
class Playlists : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QVariantList ownedPlaylists READ ownedPlaylists NOTIFY playlistsChanged)
    Q_PROPERTY(int ownedCount READ ownedCount NOTIFY playlistsChanged)
    Q_PROPERTY(int sharedCount READ sharedCount NOTIFY playlistsChanged)
    Q_PROPERTY(int revision READ revision NOTIFY playlistsChanged)

public:
    Playlists(Session *session, Playback *playback, QObject *parent = nullptr);
    ~Playlists() override;

    QVariantList ownedPlaylists() const
    {
        return m_ownedPlaylists;
    }
    int ownedCount() const
    {
        return static_cast<int>(m_ownedPlaylists.size());
    }
    int sharedCount() const
    {
        return m_sharedCount;
    }
    int revision() const
    {
        return m_revision;
    }

    /// Return the playlist with the given id, or an invalid value when the cache does not hold it.
    Q_INVOKABLE QVariant playlist(const QString &playlistId) const;
    /// Return true when the active user owns the playlist with the given id.
    Q_INVOKABLE bool isOwned(const QString &playlistId) const;

    Q_INVOKABLE void createPlaylist(const QString &name, bool isPublic = false, const QStringList &songIds = {});
    Q_INVOKABLE void createPlaylistWithSong(const QString &name, bool isPublic, const QVariant &song);
    Q_INVOKABLE void createPlaylistFromList(const QString &name, bool isPublic, const QVariantMap &list);
    Q_INVOKABLE void createPlaylistFromQueue(const QString &name, bool isPublic = false);

    Q_INVOKABLE void addSong(const QString &playlistId, const QVariant &song);
    Q_INVOKABLE void addSongs(const QString &playlistId, const QStringList &songIds);
    Q_INVOKABLE void addList(const QString &playlistId, const QVariantMap &list);

    Q_INVOKABLE void removeSongAt(const QString &playlistId, int row);
    Q_INVOKABLE void moveSong(const QString &playlistId, int fromRow, int toRow);
    Q_INVOKABLE void rename(const QString &playlistId, const QString &name);
    Q_INVOKABLE void setPublic(const QString &playlistId, bool isPublic);
    Q_INVOKABLE void remove(const QString &playlistId);

    Q_INVOKABLE void copyCode(const QString &playlistId);
    Q_INVOKABLE void saveToFile(const QString &playlistId, const QUrl &file);

Q_SIGNALS:
    void playlistsChanged();
    void playlistCreated(const QString &playlistId, const QString &name);
    void playlistRenamed(const QString &playlistId, const QString &name);
    void playlistDeleted(const QString &playlistId);
    void message(const QString &text);
    void errorOccurred(const QString &text);

private:
    void bindLibrary();
    void reload();
    bool isOwnedPlaylist(const Playlist &playlist) const;
    QString playlistName(const QString &playlistId) const;

    Session *m_session;
    Playback *m_playback;
    LibraryService *m_library = nullptr;
    QMetaObject::Connection m_libraryConnection;
    QHash<QString, Playlist> m_playlistsById;
    QVariantList m_ownedPlaylists;
    int m_sharedCount = 0;
    int m_revision = 0;
    quint64 m_reloadSerial = 0;
};
} // namespace Araeplay
