// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/playlists.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryquery.h"
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "core/queue/queuecode.h"
#include "ui/glue/playback.h"
#include "ui/glue/queuesharing.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QClipboard>
#include <QGuiApplication>

namespace Araeplay
{
namespace
{
/// Read a song id from a Song value or a map with an "id" key.
QString extractSongId(const QVariant &song)
{
    if (song.canConvert<Song>()) {
        return song.value<Song>().id;
    }
    return song.toMap().value(QStringLiteral("id")).toString();
}

LibraryQuery queryFromList(const QVariantMap &list)
{
    LibraryQuery query;
    query.entity = LibraryEntity::Song;
    query.albumId = list.value(QStringLiteral("albumId")).toString();
    query.artistId = list.value(QStringLiteral("artistId")).toString();
    query.genre = list.value(QStringLiteral("genre")).toString();
    query.playlistId = list.value(QStringLiteral("playlistId")).toString();
    query.starredOnly = list.value(QStringLiteral("starredOnly")).toBool();
    query.sort = list.value(QStringLiteral("sort")).toString();
    return query;
}

QStringList readListSongIds(LibraryStore &store, const LibraryQuery &query)
{
    QStringList ids;
    const QVariantList rows = store.fetch(query, 0, QueueCode::kMaxSongs);
    ids.reserve(rows.size());
    for (const QVariant &row : rows) {
        const QString id = row.value<Song>().id;
        if (!id.isEmpty()) {
            ids.append(id);
        }
    }
    return ids;
}
} // namespace

Playlists::Playlists(Session *session, Playback *playback, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_playback(playback)
{
    connect(m_session, &Session::libraryChanged, this, &Playlists::bindLibrary);
    connect(m_session, &Session::profileChanged, this, &Playlists::reload);
    bindLibrary();
}

Playlists::~Playlists() = default;

bool Playlists::isOwnedPlaylist(const Playlist &playlist) const
{
    return playlist.owner.isEmpty() || playlist.owner == m_session->userName();
}

QString Playlists::playlistName(const QString &playlistId) const
{
    return m_playlistsById.value(playlistId).name;
}

void Playlists::bindLibrary()
{
    LibraryService *library = m_session->library();
    if (library != m_library) {
        disconnect(m_libraryConnection);
        m_library = library;
        if (m_library) {
            m_libraryConnection = connect(m_library, &LibraryService::libraryChanged, this, &Playlists::reload);
        }
    }
    reload();
}

void Playlists::reload()
{
    const quint64 serial = ++m_reloadSerial;
    LibraryService *library = m_session->library();
    if (!library) {
        m_playlistsById.clear();
        m_ownedPlaylists.clear();
        m_sharedCount = 0;
        ++m_revision;
        Q_EMIT playlistsChanged();
        return;
    }
    library->run<QList<Playlist>>(
        [](LibraryStore &store) {
            LibraryQuery query;
            query.entity = LibraryEntity::Playlist;
            const QVariantList rows = store.fetch(query, 0, 10000);
            QList<Playlist> list;
            list.reserve(rows.size());
            for (const QVariant &row : rows) {
                list.append(row.value<Playlist>());
            }
            return list;
        },
        this,
        [this, serial](QList<Playlist> list) {
            if (serial != m_reloadSerial) {
                return;
            }
            m_playlistsById.clear();
            m_ownedPlaylists.clear();
            m_sharedCount = 0;
            for (const Playlist &item : list) {
                m_playlistsById.insert(item.id, item);
                if (isOwnedPlaylist(item)) {
                    m_ownedPlaylists.append(QVariant::fromValue(item));
                } else {
                    ++m_sharedCount;
                }
            }
            ++m_revision;
            Q_EMIT playlistsChanged();
        });
}

QVariant Playlists::playlist(const QString &playlistId) const
{
    const auto it = m_playlistsById.constFind(playlistId);
    if (it == m_playlistsById.cend()) {
        return {};
    }
    return QVariant::fromValue(it.value());
}

bool Playlists::isOwned(const QString &playlistId) const
{
    const auto it = m_playlistsById.constFind(playlistId);
    if (it == m_playlistsById.cend()) {
        return false;
    }
    return isOwnedPlaylist(it.value());
}

void Playlists::createPlaylist(const QString &name, bool isPublic, const QStringList &songIds)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    const QString trimmedName = name.trimmed();
    if (!client || !library || trimmedName.isEmpty()) {
        return;
    }
    client->createPlaylist(trimmedName, songIds, this, [this, client, trimmedName, isPublic, songIds](ApiResult<PlaylistDetail> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        Playlist created = result.value().playlist;
        if (created.id.isEmpty()) {
            m_session->refresh();
            Q_EMIT message(i18nc("@info", "Created playlist “%1”.", trimmedName));
            return;
        }
        created.name = trimmedName;
        created.owner = m_session->userName();
        if (isPublic && !created.isPublic) {
            client->updatePlaylist(created.id, std::nullopt, true, {}, {}, this, [this, client](ApiResult<Nothing> updateResult) {
                if (!updateResult.ok() && client == m_session->subsonic()) {
                    Q_EMIT errorOccurred(m_session->describe(updateResult.error()));
                }
            });
        }
        created.isPublic = isPublic;

        LibraryService *lib = m_session->library();
        lib->run<bool>(
            [created, songIds](LibraryStore &store) {
                return store.upsertPlaylist(created) && store.setPlaylistSongs(created.id, songIds);
            },
            this,
            [this, client, created](bool) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                m_session->library()->notifyChanged();
                Q_EMIT playlistCreated(created.id, created.name);
                Q_EMIT message(i18nc("@info", "Created playlist “%1”.", created.name));
            });
    });
}

void Playlists::createPlaylistWithSong(const QString &name, bool isPublic, const QVariant &song)
{
    const QString songId = extractSongId(song);
    if (songId.isEmpty()) {
        return;
    }
    createPlaylist(name, isPublic, {songId});
}

void Playlists::createPlaylistFromList(const QString &name, bool isPublic, const QVariantMap &list)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    const QString trimmedName = name.trimmed();
    if (!client || !library || trimmedName.isEmpty()) {
        return;
    }
    const LibraryQuery query = queryFromList(list);
    library->run<QStringList>(
        [query](LibraryStore &store) {
            return readListSongIds(store, query);
        },
        this,
        [this, client, trimmedName, isPublic](QStringList songIds) {
            if (client != m_session->subsonic()) {
                return;
            }
            createPlaylist(trimmedName, isPublic, songIds);
        });
}

void Playlists::createPlaylistFromQueue(const QString &name, bool isPublic)
{
    if (!m_playback) {
        return;
    }
    const QList<Song> songs = m_playback->queue()->songs();
    QStringList songIds;
    songIds.reserve(songs.size());
    for (const Song &song : songs) {
        if (!song.id.isEmpty()) {
            songIds.append(song.id);
        }
    }
    createPlaylist(name, isPublic, songIds);
}

void Playlists::addSong(const QString &playlistId, const QVariant &song)
{
    const QString songId = extractSongId(song);
    if (songId.isEmpty()) {
        return;
    }
    addSongs(playlistId, {songId});
}

void Playlists::addSongs(const QString &playlistId, const QStringList &songIds)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty() || songIds.isEmpty()) {
        return;
    }
    client->updatePlaylist(playlistId, std::nullopt, std::nullopt, songIds, {}, this, [this, client, playlistId, songIds](ApiResult<Nothing> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        m_session->library()->run<QString>(
            [playlistId, songIds](LibraryStore &store) {
                QStringList updatedIds = store.playlistSongIds(playlistId);
                updatedIds.append(songIds);
                store.setPlaylistSongs(playlistId, updatedIds);
                const std::optional<Playlist> row = store.playlistById(playlistId);
                return row ? row->name : QString();
            },
            this,
            [this, client, playlistId, count = static_cast<int>(songIds.size())](QString storedName) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                const QString name = !storedName.isEmpty() ? storedName : playlistName(playlistId);
                m_session->library()->notifyChanged();
                Q_EMIT message(i18ncp("@info", "Added 1 song to “%2”.", "Added %1 songs to “%2”.", count, name));
            });
    });
}

void Playlists::addList(const QString &playlistId, const QVariantMap &list)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty()) {
        return;
    }
    const LibraryQuery query = queryFromList(list);
    library->run<QStringList>(
        [query](LibraryStore &store) {
            return readListSongIds(store, query);
        },
        this,
        [this, client, playlistId](QStringList songIds) {
            if (client != m_session->subsonic() || songIds.isEmpty()) {
                return;
            }
            addSongs(playlistId, songIds);
        });
}

void Playlists::removeSongAt(const QString &playlistId, int row)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty() || row < 0) {
        return;
    }
    client->updatePlaylist(playlistId, std::nullopt, std::nullopt, {}, {row}, this, [this, client, playlistId, row](ApiResult<Nothing> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        m_session->library()->run<QString>(
            [playlistId, row](LibraryStore &store) {
                QStringList ids = store.playlistSongIds(playlistId);
                if (row >= 0 && row < ids.size()) {
                    ids.removeAt(row);
                    store.setPlaylistSongs(playlistId, ids);
                }
                const std::optional<Playlist> stored = store.playlistById(playlistId);
                return stored ? stored->name : QString();
            },
            this,
            [this, client, playlistId](QString storedName) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                const QString name = !storedName.isEmpty() ? storedName : playlistName(playlistId);
                m_session->library()->notifyChanged();
                Q_EMIT message(i18nc("@info", "Removed song from “%1”.", name));
            });
    });
}

void Playlists::moveSong(const QString &playlistId, int fromRow, int toRow)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty() || fromRow < 0 || toRow < 0 || fromRow == toRow) {
        return;
    }
    library->run<QStringList>(
        [playlistId, fromRow, toRow](LibraryStore &store) {
            QStringList ids = store.playlistSongIds(playlistId);
            if (fromRow < 0 || fromRow >= ids.size() || toRow < 0 || toRow >= ids.size() || fromRow == toRow) {
                return QStringList();
            }
            ids.move(fromRow, toRow);
            store.setPlaylistSongs(playlistId, ids);
            return ids;
        },
        this,
        [this, client, playlistId](QStringList ids) {
            if (client != m_session->subsonic() || !m_session->library() || ids.isEmpty()) {
                return;
            }
            m_session->library()->notifyChanged();
            client->replacePlaylistSongs(playlistId, ids, this, [this, client](ApiResult<PlaylistDetail> result) {
                if (!result.ok() && client == m_session->subsonic()) {
                    Q_EMIT errorOccurred(m_session->describe(result.error()));
                }
            });
        });
}

void Playlists::rename(const QString &playlistId, const QString &name)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    const QString trimmedName = name.trimmed();
    if (!client || !library || playlistId.isEmpty() || trimmedName.isEmpty()) {
        return;
    }
    client->updatePlaylist(playlistId, trimmedName, std::nullopt, {}, {}, this, [this, client, playlistId, trimmedName](ApiResult<Nothing> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        m_session->library()->run<bool>(
            [playlistId, trimmedName](LibraryStore &store) {
                std::optional<Playlist> row = store.playlistById(playlistId);
                if (!row) {
                    return false;
                }
                row->name = trimmedName;
                return store.upsertPlaylist(*row);
            },
            this,
            [this, client, playlistId, trimmedName](bool) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                m_session->library()->notifyChanged();
                Q_EMIT playlistRenamed(playlistId, trimmedName);
                Q_EMIT message(i18nc("@info", "Renamed playlist to “%1”.", trimmedName));
            });
    });
}

void Playlists::setPublic(const QString &playlistId, bool isPublic)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty()) {
        return;
    }
    client->updatePlaylist(playlistId, std::nullopt, isPublic, {}, {}, this, [this, client, playlistId, isPublic](ApiResult<Nothing> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        m_session->library()->run<bool>(
            [playlistId, isPublic](LibraryStore &store) {
                std::optional<Playlist> row = store.playlistById(playlistId);
                if (!row) {
                    return false;
                }
                row->isPublic = isPublic;
                return store.upsertPlaylist(*row);
            },
            this,
            [this, client, isPublic](bool) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                m_session->library()->notifyChanged();
                Q_EMIT message(isPublic ? i18nc("@info", "Playlist is now shared.") : i18nc("@info", "Playlist is now private."));
            });
    });
}

void Playlists::remove(const QString &playlistId)
{
    SubsonicClient *client = m_session->subsonic();
    LibraryService *library = m_session->library();
    if (!client || !library || playlistId.isEmpty()) {
        return;
    }
    const QString fallbackName = playlistName(playlistId);
    client->deletePlaylist(playlistId, this, [this, client, playlistId, fallbackName](ApiResult<Nothing> result) {
        if (client != m_session->subsonic() || !m_session->library()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        m_session->library()->run<QString>(
            [playlistId](LibraryStore &store) {
                const std::optional<Playlist> row = store.playlistById(playlistId);
                const QString name = row ? row->name : QString();
                store.deletePlaylist(playlistId);
                return name;
            },
            this,
            [this, client, playlistId, fallbackName](QString storedName) {
                if (client != m_session->subsonic() || !m_session->library()) {
                    return;
                }
                const QString name = !storedName.isEmpty() ? storedName : fallbackName;
                m_session->library()->notifyChanged();
                Q_EMIT playlistDeleted(playlistId);
                Q_EMIT message(i18nc("@info", "Deleted playlist “%1”.", name));
            });
    });
}

void Playlists::copyCode(const QString &playlistId)
{
    LibraryService *library = m_session->library();
    if (!library || playlistId.isEmpty()) {
        return;
    }
    struct ExportData {
        QString name;
        QStringList ids;
    };
    const QString fallbackName = playlistName(playlistId);
    library->run<ExportData>(
        [playlistId, fallbackName](LibraryStore &store) {
            ExportData data;
            const std::optional<Playlist> row = store.playlistById(playlistId);
            data.name = row ? row->name : fallbackName;
            data.ids = store.playlistSongIds(playlistId);
            return data;
        },
        this,
        [this](ExportData data) {
            QueueCode::Error err = QueueCode::Error::None;
            const QString code = QueueCode::encodePlaylist(data.name, data.ids, &err);
            if (code.isEmpty()) {
                Q_EMIT errorOccurred(QueueSharing::errorText(err));
                return;
            }
            if (QClipboard *clipboard = QGuiApplication::clipboard()) {
                clipboard->setText(code);
            }
            Q_EMIT message(i18nc("@info", "Playlist code copied"));
        });
}

void Playlists::saveToFile(const QString &playlistId, const QUrl &file)
{
    LibraryService *library = m_session->library();
    if (!library || playlistId.isEmpty()) {
        return;
    }
    struct ExportData {
        QString name;
        QStringList ids;
    };
    const QString fallbackName = playlistName(playlistId);
    library->run<ExportData>(
        [playlistId, fallbackName](LibraryStore &store) {
            ExportData data;
            const std::optional<Playlist> row = store.playlistById(playlistId);
            data.name = row ? row->name : fallbackName;
            data.ids = store.playlistSongIds(playlistId);
            return data;
        },
        this,
        [this, file](ExportData data) {
            QueueCode::Error err = QueueCode::Error::None;
            const QString code = QueueCode::encodePlaylist(data.name, data.ids, &err);
            if (code.isEmpty()) {
                Q_EMIT errorOccurred(QueueSharing::errorText(err));
                return;
            }
            if (!file.isLocalFile() || !QueueCode::writeFile(file.toLocalFile(), code)) {
                Q_EMIT errorOccurred(i18nc("@info", "The file cannot be written."));
                return;
            }
            Q_EMIT message(i18nc("@info", "Playlist saved"));
        });
}
} // namespace Araeplay
