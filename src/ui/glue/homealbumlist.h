// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "ui/glue/session.h"

#include <QAbstractListModel>
#include <QPointer>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// One row of albums of the Home page: the albums that the server lists for one type of getAlbumList2.
///
/// The types are "recent" (last played), "frequent" (most played), "newest" (last added), and "random" (the Discover row).
/// The model first shows the list that the library cache holds, and then asks the server when the list is older than its lifetime
/// (lifetimeMs()), or when refresh() is called. The answer goes to the cache (HomeListStore) and replaces the rows.
///
/// Offline mode: the model never sends a request. It shows the cached list, only with the albums that are ready offline (the same
/// rule as the other album lists). When the application goes online again, the model reads the list again and asks when it is old.
/// A failed request keeps the rows that the model has and shows no error: the list is a convenience, and the user has the other pages.
///
/// The role names are the property names of Album (see records.h). The session must outlive the model.
class HomeAlbumList : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::Session *session READ session WRITE setSession NOTIFY sessionChanged)
    /// "recent", "frequent", "newest", or "random".
    Q_PROPERTY(QString kind READ kind WRITE setKind NOTIFY kindChanged)
    /// True while a request to the server is on its way.
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    /// True when the model has read the cached list. A page that waits for it does not flash an empty state.
    Q_PROPERTY(bool loaded READ isLoaded NOTIFY loadedChanged)

public:
    /// The number of albums that one request asks for.
    static constexpr int kSize = 20;

    explicit HomeAlbumList(QObject *parent = nullptr);

    /// The types of the lists, in the order of the page.
    static QStringList kinds();
    /// The time for which a list stays current. A newer list than this is not asked for again when the page opens.
    static qint64 lifetimeMs(const QString &kind);

    Session *session() const
    {
        return m_session;
    }
    void setSession(Session *session);

    QString kind() const
    {
        return m_kind;
    }
    void setKind(const QString &kind);

    bool isLoading() const
    {
        return m_loading;
    }
    int count() const
    {
        return int(m_albums.size());
    }
    bool isLoaded() const
    {
        return m_loaded;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// The album in a row as an Album value. Invalid for a wrong row.
    Q_INVOKABLE QVariant item(int row) const;
    /// Ask the server for the list now, also when the cached list is current. Nothing happens in offline mode.
    Q_INVOKABLE void refresh();

Q_SIGNALS:
    void sessionChanged();
    void kindChanged();
    void loadingChanged();
    void countChanged();
    void loadedChanged();

private:
    /// Read the cached list, show it, and then ask the server when the list is old.
    void load();
    /// Ask the server. Without "force" the request goes out only when the list is not current.
    void fetch(bool force);
    void setAlbums(const QList<Album> &albums);
    void setLoading(bool loading);
    void setLoaded(bool loaded);
    bool isOffline() const;

    QPointer<Session> m_session;
    QString m_kind;
    QList<Album> m_albums;
    qint64 m_fetchedAtMs = 0; ///< The time of the list that the cache holds. 0 when it holds none.
    bool m_loading = false;
    bool m_loaded = false;
    int m_generation = 0; ///< Changes with each load and each server change. The answer of an older one is dropped.
};
} // namespace Araeplay
