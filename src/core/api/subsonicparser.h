// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/artistinfo.h"
#include "core/api/records.h"

#include <QByteArray>
#include <QJsonObject>

namespace Araeplay
{
/// Parse the JSON answers of the Subsonic API.
/// The functions take the object inside "subsonic-response" unless the name says otherwise.
namespace SubsonicParser
{
/// Check the envelope of an answer. Return the "subsonic-response" object when its status is "ok".
/// Return a Server error (or an Auth error for the codes 40 and 41) when the status is "failed".
ApiResult<QJsonObject> parseEnvelope(const QByteArray &body);

ServerInfo parseServerInfo(const QJsonObject &response);
ApiResult<ScanStatus> parseScanStatus(const QJsonObject &response);
ApiResult<QList<Artist>> parseArtists(const QJsonObject &response);
ApiResult<QList<Album>> parseAlbumList(const QJsonObject &response);
ApiResult<AlbumDetail> parseAlbumDetail(const QJsonObject &response);
ApiResult<QList<Genre>> parseGenres(const QJsonObject &response);
ApiResult<QList<Playlist>> parsePlaylists(const QJsonObject &response);
ApiResult<PlaylistDetail> parsePlaylistDetail(const QJsonObject &response);
/// The reply of createPlaylist. Return an empty PlaylistDetail when the answer has no "playlist" object.
ApiResult<PlaylistDetail> parseCreatePlaylist(const QJsonObject &response);
ApiResult<StarredItems> parseStarred(const QJsonObject &response);
/// The reply of search3.
ApiResult<SearchResults> parseSearchResults(const QJsonObject &response);
/// The reply of getSimilarSongs2. The list is empty when the server has no similar songs.
ApiResult<QList<Song>> parseSimilarSongs(const QJsonObject &response);
/// The reply of getArtistInfo2. The biography is plain text. An address that is not http or https, and a MusicBrainz id that is not a UUID, are left out.
/// A similar artist with no id, or with the id "-1" (Navidrome gives that to an artist that its library does not have), is left out.
ApiResult<ArtistInfo> parseArtistInfo(const QJsonObject &response);
/// The reply of getSong.
ApiResult<Song> parseSongResponse(const QJsonObject &response);
/// The reply of getRandomSongs.
ApiResult<QList<Song>> parseRandomSongs(const QJsonObject &response);
ApiResult<ServerCapabilities> parseCapabilities(const QJsonObject &response);
/// The reply of getLyricsBySongId: the sets of lyrics of the song (the main track only). The list is empty for a song without lyrics.
/// The offset of a set is applied to the start of its lines.
ApiResult<QList<StructuredLyrics>> parseLyricsList(const QJsonObject &response);
/// The reply of getLyrics: the text of the lyrics. The text is empty when the server has no lyrics for the song.
ApiResult<QString> parseLyrics(const QJsonObject &response);
/// The reply of getPlayQueue. The current song is a song id. The first entry with this id is the current song.
ApiResult<ServerPlayQueue> parsePlayQueue(const QJsonObject &response);
/// The reply of getPlayQueueByIndex.
ApiResult<ServerPlayQueue> parsePlayQueueByIndex(const QJsonObject &response);
/// The reply of getBookmarks. The list is empty when the user has no bookmarks.
ApiResult<QList<Bookmark>> parseBookmarks(const QJsonObject &response);
/// The reply of getInternetRadioStations. The list is empty when the server has no stations.
ApiResult<QList<InternetRadioStation>> parseInternetRadioStations(const QJsonObject &response);

// Single items. The tests use these directly.
Artist parseArtist(const QJsonObject &object);
Album parseAlbum(const QJsonObject &object);
Song parseSong(const QJsonObject &object);
Playlist parsePlaylist(const QJsonObject &object);
Bookmark parseBookmark(const QJsonObject &object);
InternetRadioStation parseInternetRadioStation(const QJsonObject &object);
} // namespace SubsonicParser
} // namespace Araeplay
