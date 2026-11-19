// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QList>
#include <QMetaType>
#include <QObject>
#include <QString>
#include <QStringList>

#include <optional>

namespace Araeplay
{
/// A sort order of a list: a field name and a direction. C++ and QML share this type.
/// An empty field means "the default order". An unknown field also gives the default order of the list.
/// The ascending order is the natural order of the field: A to Z, small to large, old to new.
/// The items that have no value (a year of 0, no date) come last in both directions.
/// Items that are equal in the field keep a fixed order, so a list never changes order between two reads.
struct SortSpec {
    Q_GADGET
    Q_PROPERTY(QString field MEMBER field)
    Q_PROPERTY(bool descending MEMBER descending)

public:
    QString field;
    bool descending = false;

    bool isEmpty() const
    {
        return field.isEmpty();
    }

    friend bool operator==(const SortSpec &, const SortSpec &) = default;
};

/// The kinds of list that keep one saved sort order each.
enum class SortList {
    Albums,
    Artists,
    Songs,
    Playlists,
    History,
};

/// The places where a list shows. A context knows the fields that make sense in it, and its default order.
enum class SortContext {
    Albums, ///< All albums, and the albums of the favorites.
    ArtistAlbums, ///< The albums of one artist.
    Artists,
    Songs, ///< All songs, the songs of a genre, and the favorite songs.
    AlbumSongs,
    PlaylistSongs,
    SearchSongs,
    Playlists,
    History, ///< The plays of the user, newest first. The list is not in the library tables (see PlayHistoryStore).
};

/// The names of the fields. The names are the values of SortSpec::field.
namespace SortField
{
inline const QString Name = QStringLiteral("name"); ///< Albums, artists, playlists.
inline const QString Time = QStringLiteral("time"); ///< The history: the time of the play.
inline const QString Title = QStringLiteral("title"); ///< Songs.
inline const QString Artist = QStringLiteral("artist"); ///< Albums, songs.
inline const QString Album = QStringLiteral("album"); ///< Songs: the album name, then the disc and track number.
inline const QString Year = QStringLiteral("year");
inline const QString Added = QStringLiteral("added"); ///< Albums: the date of the first scan. Songs: the same date of their album.
inline const QString Plays = QStringLiteral("plays"); ///< Albums and artists: the plays of their songs.
inline const QString Rating = QStringLiteral("rating");
inline const QString Albums = QStringLiteral("albums"); ///< Artists: the number of albums.
inline const QString Songs = QStringLiteral("songs"); ///< Playlists: the number of songs.
inline const QString Duration = QStringLiteral("duration");
inline const QString Changed = QStringLiteral("changed"); ///< Playlists: the date of the last change.
inline const QString Order = QStringLiteral("order"); ///< Songs: the order of the album (disc, track) or of the playlist (position).
inline const QString Relevance = QStringLiteral("relevance"); ///< Search results: the order of the server. This field never sorts in the library.
inline const QString Random = QStringLiteral("random"); ///< Songs: a new random order at each read. For the queue, not for a view.
} // namespace SortField

/// The text that sorts a name: the accents and the case are gone ("Émile" and "emile" are the same), so that SQLite compares plain bytes.
/// The library stores this text in the columns named sort_key, artist_key, and album_key.
QString sortText(const QString &text);

/// The kind of list that a context belongs to.
SortList sortListOf(SortContext context);
/// The name of a kind of list ("albums", "artists", "songs", "playlists", "history"), and the kind for a name.
QString sortListName(SortList list);
std::optional<SortList> sortListFromName(const QString &name);
/// The name of a context ("albums", "artistAlbums", "artists", "songs", "albumSongs", "playlistSongs", "searchSongs", "playlists", "history"), and the context for a name.
QString sortContextName(SortContext context);
std::optional<SortContext> sortContextFromName(const QString &name);

/// The fields that the user can choose in a context, in the order of the menu.
QStringList sortFields(SortContext context);
/// The order that a list has when the user chose nothing.
SortSpec defaultSort(SortContext context);
/// The order that a list shows: the saved order of the user when the context offers its field, else the default order.
SortSpec effectiveSort(SortContext context, const SortSpec &saved);

/// Sort a list of songs that did not come from the library (the results of a search on the server). The order is the same as
/// the order of the library query for the same field. The field "relevance" keeps the order of the list (the descending order reverses it).
void sortSongs(QList<Song> &songs, const SortSpec &spec);
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::SortSpec)
