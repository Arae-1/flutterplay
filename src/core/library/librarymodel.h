// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/libraryquery.h"
#include "core/library/libraryservice.h"

#include <QAbstractListModel>
#include <QHash>
#include <QMetaObject>
#include <QVariantList>

namespace Araeplay
{
/// A list of library items for a view. The model reads the items from the cache page by page.
/// It never holds the whole library: the view asks for more rows with canFetchMore and fetchMore.
///
/// The role names are the property names of the item type. Albums have "name", "artistName", "coverArtId", and so on.
/// See records.h for the properties of Album, Artist, Song, Genre, and Playlist.
///
/// When the cache changes (a sync writes data), the model reads the rows that it holds again.
class LibraryModel : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::LibraryService *library READ library WRITE setLibrary NOTIFY libraryServiceChanged)
    /// "album", "artist", "song", "genre", or "playlist".
    Q_PROPERTY(QString entity READ entity WRITE setEntity NOTIFY entityChanged)
    /// The sort order (see sortspec.h). An empty field gives the default order of the entity.
    Q_PROPERTY(Araeplay::SortSpec sort READ sort WRITE setSort NOTIFY sortChanged)
    Q_PROPERTY(QString albumId READ albumId WRITE setAlbumId NOTIFY albumIdChanged)
    Q_PROPERTY(QString artistId READ artistId WRITE setArtistId NOTIFY artistIdChanged)
    Q_PROPERTY(QString genre READ genre WRITE setGenre NOTIFY genreChanged)
    Q_PROPERTY(QString playlistId READ playlistId WRITE setPlaylistId NOTIFY playlistIdChanged)
    Q_PROPERTY(QString playlistOwner READ playlistOwner WRITE setPlaylistOwner NOTIFY filterChanged)
    Q_PROPERTY(bool sharedPlaylistsOnly READ sharedPlaylistsOnly WRITE setSharedPlaylistsOnly NOTIFY filterChanged)
    Q_PROPERTY(bool starredOnly READ starredOnly WRITE setStarredOnly NOTIFY starredOnlyChanged)
    /// Only what is ready offline (see LibraryQuery::playableOnly). The counts of the items are the counts of the ready songs.
    Q_PROPERTY(bool playableOnly READ playableOnly WRITE setPlayableOnly NOTIFY playableOnlyChanged)
    /// The number of items in the whole list. -1 until the first page has arrived.
    Q_PROPERTY(int totalCount READ totalCount NOTIFY totalCountChanged)
    /// True while a page is on its way.
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)

public:
    /// The number of rows for each request.
    static constexpr int kPageSize = 100;

    explicit LibraryModel(QObject *parent = nullptr);

    LibraryService *library() const
    {
        return m_library;
    }
    void setLibrary(LibraryService *library);

    QString entity() const;
    void setEntity(const QString &entity);

    SortSpec sort() const
    {
        return m_query.sort;
    }
    void setSort(const SortSpec &sort);

    QString albumId() const
    {
        return m_query.albumId;
    }
    void setAlbumId(const QString &albumId);

    QString artistId() const
    {
        return m_query.artistId;
    }
    void setArtistId(const QString &artistId);

    QString genre() const
    {
        return m_query.genre;
    }
    void setGenre(const QString &genre);

    QString playlistId() const
    {
        return m_query.playlistId;
    }
    void setPlaylistId(const QString &playlistId);

    QString playlistOwner() const
    {
        return m_query.playlistOwner;
    }
    void setPlaylistOwner(const QString &playlistOwner);

    bool sharedPlaylistsOnly() const
    {
        return m_query.sharedPlaylistsOnly;
    }
    void setSharedPlaylistsOnly(bool sharedPlaylistsOnly);

    bool starredOnly() const
    {
        return m_query.starredOnly;
    }
    void setStarredOnly(bool starredOnly);

    bool playableOnly() const
    {
        return m_query.playableOnly;
    }
    void setPlayableOnly(bool playableOnly);

    int totalCount() const
    {
        return m_total;
    }

    bool isLoading() const
    {
        return m_pending;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    bool canFetchMore(const QModelIndex &parent) const override;
    void fetchMore(const QModelIndex &parent) override;

    /// The item in a row as a QVariant that holds the record (Album, Song, and so on). Invalid for a wrong row.
    Q_INVOKABLE QVariant item(int row) const;

Q_SIGNALS:
    void libraryServiceChanged();
    void entityChanged();
    void sortChanged();
    void albumIdChanged();
    void artistIdChanged();
    void genreChanged();
    void playlistIdChanged();
    void playlistOwnerChanged();
    void sharedPlaylistsOnlyChanged();
    void starredOnlyChanged();
    void playableOnlyChanged();
    void filterChanged();
    void totalCountChanged();
    void loadingChanged();

private:
    struct Page {
        QVariantList rows;
        int total = 0;
    };

    /// Start again with an empty list. The view then asks for the first page.
    void reset();
    /// Read the rows that the model holds again and replace them when they differ.
    void refresh();
    void requestPage(int offset, int limit, std::function<void(Page)> done);
    void updateRoles();
    /// Set one field of the query. Start again and return true when the value is new.
    template<typename T>
    bool changeQuery(T LibraryQuery::*member, const T &value);
    void setPending(bool pending);
    void setTotal(int total);
    static QString identityOf(const QVariant &row);

    LibraryService *m_library = nullptr;
    LibraryQuery m_query;
    const QMetaObject *m_recordType = nullptr;
    QHash<int, QByteArray> m_roleNames;

    QVariantList m_rows;
    int m_total = -1;
    bool m_pending = false;
    int m_generation = 0; ///< Changes with every reset and refresh. Pages of an older generation are dropped.
};
} // namespace Araeplay
