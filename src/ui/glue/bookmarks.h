// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QString>
#include <QVariant>

namespace Araeplay
{
class Playback;
class Session;
class SubsonicClient;

/// The bookmarks of the user on the server.
///
/// The model follows the session: it loads bookmarks when the session enters the Ready state,
/// clears them when the server disconnects, and reloads them on refresh().
/// The session and playback objects must outlive this object.
class Bookmarks : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    Q_PROPERTY(bool loaded READ isLoaded NOTIFY loadedChanged)
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)

public:
    Bookmarks(Session *session, Playback *playback, QObject *parent = nullptr);
    ~Bookmarks() override;

    int count() const
    {
        return static_cast<int>(m_bookmarks.size());
    }
    bool isLoading() const
    {
        return m_loading;
    }
    bool isLoaded() const
    {
        return m_loaded;
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// Return the song of a row as a Song value, or an invalid value for an invalid row.
    Q_INVOKABLE QVariant item(int row) const;
    /// Reload bookmarks from the server.
    Q_INVOKABLE void refresh();
    /// Create or update a bookmark on the server.
    Q_INVOKABLE void createBookmark(const QString &songId, qint64 positionMs, const QString &comment = {});
    /// Create or update a bookmark for the current song and position.
    Q_INVOKABLE void bookmarkCurrent(const QString &comment = {});
    /// Delete the bookmark of a song from the server.
    Q_INVOKABLE void deleteBookmark(const QString &songId);
    /// Play the song of a row and seek to its saved position.
    Q_INVOKABLE void playBookmark(int row);

Q_SIGNALS:
    void countChanged();
    void loadingChanged();
    void loadedChanged();
    void errorChanged();
    void bookmarkCreated(const QString &songId);
    void bookmarkDeleted(const QString &songId);
    void message(const QString &text);
    void errorOccurred(const QString &text);

private:
    void handleSessionChange();
    void clear();
    void setBookmarks(const QList<Bookmark> &bookmarks);
    void setLoading(bool loading);
    void setLoaded(bool loaded);
    void setError(const QString &message);

    Session *m_session;
    Playback *m_playback;
    QPointer<SubsonicClient> m_client;
    QList<Bookmark> m_bookmarks;
    bool m_loading = false;
    bool m_loaded = false;
    QString m_errorMessage;
    quint64 m_generation = 0;
};
} // namespace Araeplay
