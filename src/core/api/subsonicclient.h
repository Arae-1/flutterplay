// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/artistinfo.h"
#include "core/api/httptransport.h"
#include "core/api/records.h"
#include "core/api/serverprofile.h"

#include <QJsonObject>
#include <QObject>
#include <QUrlQuery>

#include <functional>
#include <optional>
#include <type_traits>

namespace Araeplay
{
/// Client for the OpenSubsonic API with token authentication.
/// All calls are asynchronous. The callback runs on the thread of the context object.
/// The callback does not run when the context object is deleted before the answer comes.
class SubsonicClient : public QObject
{
    Q_OBJECT

public:
    template<typename T>
    using Callback = std::function<void(ApiResult<std::conditional_t<std::is_void_v<T>, Nothing, T>>)>;

    /// The largest page size that Navidrome accepts for getAlbumList2.
    static constexpr int kMaxAlbumPageSize = 500;
    /// The most songs that getRandomSongs gives, from the documentation of the API.
    static constexpr int kMaxRandomSongs = 500;

    SubsonicClient(const ServerProfile &profile, const QString &password, HttpTransport *transport, QObject *parent = nullptr);

    const ServerProfile &profile() const
    {
        return m_profile;
    }

    /// The signed URL of an endpoint. Each call makes a new salt.
    QUrl requestUrl(const QString &endpoint, const QUrlQuery &parameters = {}) const;

    /// The signed URL of a cover art image. A size of zero asks for the original size.
    QUrl coverArtUrl(const QString &coverArtId, int size = 0) const;

    /// The signed URL that streams a song. Without a bit rate limit the URL asks for the original file (format "raw").
    /// A limit is in kilobits per second. A start offset above 0 (in whole seconds) makes the server start the stream at that
    /// time of the song. Use it only when the server has the capability "transcodeOffset". The URL holds the login token: do not log it.
    /// A "format" (for example "mp3", "opus", or "aac") asks for a transcode to that format. Without a limit and without a format
    /// the URL asks for the original file. The offline cache sets the format, so the file has the format that the user chose.
    QUrl streamUrl(const QString &songId, int maxBitRateKbps = 0, int startOffsetSeconds = 0, const QString &format = {}) const;

    /// What the server supports. Plain until detectCapabilities() has finished.
    const ServerCapabilities &capabilities() const
    {
        return m_capabilities;
    }

    /// True when the server answered the read of the extensions (also with an error that means "no extensions").
    bool capabilitiesDetected() const
    {
        return m_capabilitiesDetected;
    }

    /// Read the extensions of the server and use them for the play queue calls. The callback runs when the
    /// read is done. A server that fails the read is treated like a server without extensions.
    void detectCapabilities(QObject *context, std::function<void()> done);

    /// Ask the server if it is there. This is the one call that the gate of the transport lets through in the offline mode (the health
    /// probe). A "timeoutMs" above 0 replaces the standard time-out of a request.
    void ping(QObject *context, Callback<ServerInfo> done, int timeoutMs = 0);
    void getScanStatus(QObject *context, Callback<ScanStatus> done);
    void getArtists(QObject *context, Callback<QList<Artist>> done);
    /// type is a getAlbumList2 type such as "alphabeticalByName". size is at most kMaxAlbumPageSize.
    void getAlbumList(const QString &type, int size, int offset, QObject *context, Callback<QList<Album>> done);
    void getAlbum(const QString &albumId, QObject *context, Callback<AlbumDetail> done);
    void getGenres(QObject *context, Callback<QList<Genre>> done);
    void getPlaylists(QObject *context, Callback<QList<Playlist>> done);
    void getPlaylist(const QString &playlistId, QObject *context, Callback<PlaylistDetail> done);
    /// Create a playlist on the server with the given name and songs.
    void createPlaylist(const QString &name, const QStringList &songIds, QObject *context, Callback<PlaylistDetail> done);
    /// Replace all songs of a playlist on the server.
    void replacePlaylistSongs(const QString &playlistId, const QStringList &songIds, QObject *context, Callback<PlaylistDetail> done);
    /// Change the name, the public state, or the songs of a playlist on the server.
    void updatePlaylist(const QString &playlistId,
                        const std::optional<QString> &name,
                        const std::optional<bool> &isPublic,
                        const QStringList &songIdsToAdd,
                        const QList<int> &songIndexesToRemove,
                        QObject *context,
                        Callback<void> done);
    /// Delete a playlist on the server.
    void deletePlaylist(const QString &playlistId, QObject *context, Callback<void> done);
    void getStarred(QObject *context, Callback<StarredItems> done);
    /// Search the artists, albums, and songs on the server. "count" is the largest number of results of each kind.
    /// The call only reads. An empty query returns everything on Navidrome, so callers send a query with text.
    void search(const QString &query, int count, QObject *context, Callback<SearchResults> done);
    /// Songs that are like a song, an album, or an artist (getSimilarSongs2). The call takes the id of one of them.
    /// Navidrome needs an external source for this (Last.fm). Without it, the list is empty.
    void getSimilarSongs(const QString &id, int count, QObject *context, Callback<QList<Song>> done);
    /// The biography and the similar artists of an artist (getArtistInfo2). "count" is the most similar artists. Navidrome may ask outside
    /// services for this, so call it only when the user allowed it.
    void getArtistInfo(const QString &artistId, int count, QObject *context, Callback<ArtistInfo> done);
    /// One song (getSong). A song that the server does not have gives the error kind Server with the code 70.
    void getSong(const QString &songId, QObject *context, Callback<Song> done);
    /// Random songs from the whole library (getRandomSongs). "size" is at most kMaxRandomSongs.
    void getRandomSongs(int size, QObject *context, Callback<QList<Song>> done);
    /// The structured lyrics of a song (OpenSubsonic extension "songLyrics"). Use it only when capabilities().songLyrics is true.
    void getLyricsBySongId(const QString &songId, QObject *context, Callback<QList<StructuredLyrics>> done);
    /// The plain text lyrics for an artist and a title (the older call getLyrics). The text is empty when there are none.
    void getLyrics(const QString &artist, const QString &title, QObject *context, Callback<QString> done);
    void getOpenSubsonicExtensions(QObject *context, Callback<ServerCapabilities> done);

    /// Read the play queue that the server stores. The call uses the index based endpoint when the server has it.
    void getPlayQueue(QObject *context, Callback<ServerPlayQueue> done);
    /// Store the play queue on the server. This replaces the queue of the user, also for other apps.
    /// An empty list of songs clears the stored queue. The current index is ignored then.
    /// The call uses the index based endpoint and a POST body when the server supports them.
    void savePlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, QObject *context, Callback<Nothing> done);

    /// Tell the server about a play of a song (scrobble). "playedAtMs" is the time at which the play started, in
    /// milliseconds since 1 January 1970. With "submission" false the call only tells the server that the song plays now.
    /// With "submission" true the server counts a play. The call changes data on the server.
    void scrobble(const QString &songId, qint64 playedAtMs, bool submission, QObject *context, Callback<Nothing> done);
    /// Star or unstar a song, an album, or an artist.
    void setStarred(ItemKind kind, const QString &id, bool starred, QObject *context, Callback<Nothing> done);
    /// Set the rating of a song, from 1 to 5. A rating of 0 removes it.
    void setRating(const QString &songId, int rating, QObject *context, Callback<Nothing> done);

    /// Read all bookmarks of the user from the server.
    void getBookmarks(QObject *context, Callback<QList<Bookmark>> done);
    /// Create or update a bookmark for a song at a position in milliseconds.
    void createBookmark(const QString &songId, qint64 positionMs, const QString &comment, QObject *context, Callback<Nothing> done);
    /// Delete the bookmark of a song on the server.
    void deleteBookmark(const QString &songId, QObject *context, Callback<Nothing> done);

    /// Read all internet radio stations from the server.
    void getInternetRadioStations(QObject *context, Callback<QList<InternetRadioStation>> done);
    /// Create an internet radio station on the server.
    void createInternetRadioStation(const QString &name, const QString &streamUrl, const QString &homePageUrl, QObject *context, Callback<Nothing> done);
    /// Update an internet radio station on the server.
    void updateInternetRadioStation(const QString &id,
                                    const QString &name,
                                    const QString &streamUrl,
                                    const QString &homePageUrl,
                                    QObject *context,
                                    Callback<Nothing> done);
    /// Delete an internet radio station on the server.
    void deleteInternetRadioStation(const QString &id, QObject *context, Callback<Nothing> done);

private:
    using EnvelopeCallback = std::function<void(ApiResult<QJsonObject>)>;
    struct SendOptions {
        /// The arguments, also the login token, go in the body of a POST request and not in the address.
        bool post = false;
        /// The request goes out also in the offline mode (the gate of the transport).
        bool bypassGate = false;
        /// A time-out in milliseconds that replaces the standard one. 0 keeps the standard.
        int timeoutMs = 0;
    };
    void send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done);
    void send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done, const SendOptions &options);

    /// Send a call that changes data and returns no data. The arguments go in a POST body when the server supports it.
    void sendAction(const QString &endpoint, const QUrlQuery &parameters, QObject *context, Callback<Nothing> done);

    template<typename T>
    void call(const QString &endpoint,
              const QUrlQuery &parameters,
              QObject *context,
              ApiResult<T> (*parse)(const QJsonObject &),
              Callback<T> done);

    ServerProfile m_profile;
    QString m_password;
    HttpTransport *m_transport;
    ServerCapabilities m_capabilities;
    bool m_capabilitiesDetected = false;
};

template<typename T>
void SubsonicClient::call(const QString &endpoint, const QUrlQuery &parameters, QObject *context, ApiResult<T> (*parse)(const QJsonObject &), Callback<T> done)
{
    send(endpoint, parameters, context, [parse, done = std::move(done)](ApiResult<QJsonObject> envelope) {
        if (!envelope.ok()) {
            done(envelope.error());
            return;
        }
        done(parse(envelope.value()));
    });
}
} // namespace Araeplay
