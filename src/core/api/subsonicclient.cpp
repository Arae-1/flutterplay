// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/subsonicclient.h"

#include "core/api/subsonicauth.h"
#include "core/api/subsonicparser.h"

#include <QNetworkReply>

namespace Araeplay
{
namespace
{
const QString kApiVersion = QStringLiteral("1.16.1");
const QString kClientName = QStringLiteral("araeplay");
} // namespace

SubsonicClient::SubsonicClient(const ServerProfile &profile, const QString &password, HttpTransport *transport, QObject *parent)
    : QObject(parent)
    , m_profile(profile)
    , m_password(password)
    , m_transport(transport)
{
}

QUrl SubsonicClient::requestUrl(const QString &endpoint, const QUrlQuery &parameters) const
{
    const QString salt = SubsonicAuth::makeSalt();

    QUrlQuery query;
    query.addQueryItem(QStringLiteral("u"), m_profile.userName);
    query.addQueryItem(QStringLiteral("t"), SubsonicAuth::makeToken(m_password, salt));
    query.addQueryItem(QStringLiteral("s"), salt);
    query.addQueryItem(QStringLiteral("v"), kApiVersion);
    query.addQueryItem(QStringLiteral("c"), kClientName);
    query.addQueryItem(QStringLiteral("f"), QStringLiteral("json"));
    const auto items = parameters.queryItems();
    for (const auto &item : items) {
        query.addQueryItem(item.first, item.second);
    }

    QUrl url = HttpTransport::appendPath(m_profile.baseUrl, QStringLiteral("rest/") + endpoint);
    url.setQuery(query);
    return url;
}

QUrl SubsonicClient::coverArtUrl(const QString &coverArtId, int size) const
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), coverArtId);
    if (size > 0) {
        parameters.addQueryItem(QStringLiteral("size"), QString::number(size));
    }
    return requestUrl(QStringLiteral("getCoverArt"), parameters);
}

QUrl SubsonicClient::streamUrl(const QString &songId, int maxBitRateKbps, int startOffsetSeconds, const QString &format) const
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    if (maxBitRateKbps > 0) {
        parameters.addQueryItem(QStringLiteral("maxBitRate"), QString::number(maxBitRateKbps));
    }
    if (!format.isEmpty()) {
        parameters.addQueryItem(QStringLiteral("format"), format);
    } else if (maxBitRateKbps <= 0) {
        parameters.addQueryItem(QStringLiteral("format"), QStringLiteral("raw"));
    }
    if (startOffsetSeconds > 0) {
        parameters.addQueryItem(QStringLiteral("timeOffset"), QString::number(startOffsetSeconds));
    }
    return requestUrl(QStringLiteral("stream"), parameters);
}

void SubsonicClient::send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done)
{
    send(endpoint, parameters, context, std::move(done), SendOptions());
}

void SubsonicClient::send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done, const SendOptions &options)
{
    QUrl url = requestUrl(endpoint, parameters);
    const HttpTransport::Gate gate = options.bypassGate ? HttpTransport::Gate::Bypass : HttpTransport::Gate::Respect;
    QNetworkReply *reply = nullptr;
    if (options.post) {
        const QByteArray body = url.query(QUrl::FullyEncoded).toUtf8();
        url.setQuery(QString());
        reply = m_transport->postForm(HttpTransport::makeRequest(url, options.timeoutMs), body, gate);
    } else {
        reply = m_transport->get(HttpTransport::makeRequest(url, options.timeoutMs), gate);
    }
    // The callback must not use the client: the client can end before the answer comes.
    connect(reply, &QNetworkReply::finished, context, [transport = m_transport, reply, done = std::move(done)]() {
        const ApiResult<QByteArray> body = transport->takeApiBody(reply);
        if (!body.ok()) {
            done(body.error());
            return;
        }
        done(SubsonicParser::parseEnvelope(body.value()));
    });
}

void SubsonicClient::ping(QObject *context, Callback<ServerInfo> done, int timeoutMs)
{
    SendOptions options;
    options.bypassGate = true;
    options.timeoutMs = timeoutMs;
    send(
        QStringLiteral("ping"),
        {},
        context,
        [done = std::move(done)](ApiResult<QJsonObject> envelope) {
            if (!envelope.ok()) {
                done(envelope.error());
                return;
            }
            done(SubsonicParser::parseServerInfo(envelope.value()));
        },
        options);
}

void SubsonicClient::getScanStatus(QObject *context, Callback<ScanStatus> done)
{
    call<ScanStatus>(QStringLiteral("getScanStatus"), {}, context, SubsonicParser::parseScanStatus, std::move(done));
}

void SubsonicClient::getArtists(QObject *context, Callback<QList<Artist>> done)
{
    call<QList<Artist>>(QStringLiteral("getArtists"), {}, context, SubsonicParser::parseArtists, std::move(done));
}

void SubsonicClient::getAlbumList(const QString &type, int size, int offset, QObject *context, Callback<QList<Album>> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("type"), type);
    parameters.addQueryItem(QStringLiteral("size"), QString::number(size));
    parameters.addQueryItem(QStringLiteral("offset"), QString::number(offset));
    call<QList<Album>>(QStringLiteral("getAlbumList2"), parameters, context, SubsonicParser::parseAlbumList, std::move(done));
}

void SubsonicClient::getAlbum(const QString &albumId, QObject *context, Callback<AlbumDetail> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), albumId);
    call<AlbumDetail>(QStringLiteral("getAlbum"), parameters, context, SubsonicParser::parseAlbumDetail, std::move(done));
}

void SubsonicClient::getGenres(QObject *context, Callback<QList<Genre>> done)
{
    call<QList<Genre>>(QStringLiteral("getGenres"), {}, context, SubsonicParser::parseGenres, std::move(done));
}

void SubsonicClient::getPlaylists(QObject *context, Callback<QList<Playlist>> done)
{
    call<QList<Playlist>>(QStringLiteral("getPlaylists"), {}, context, SubsonicParser::parsePlaylists, std::move(done));
}

void SubsonicClient::getPlaylist(const QString &playlistId, QObject *context, Callback<PlaylistDetail> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), playlistId);
    call<PlaylistDetail>(QStringLiteral("getPlaylist"), parameters, context, SubsonicParser::parsePlaylistDetail, std::move(done));
}

void SubsonicClient::createPlaylist(const QString &name, const QStringList &songIds, QObject *context, Callback<PlaylistDetail> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("name"), name);
    for (const QString &id : songIds) {
        parameters.addQueryItem(QStringLiteral("songId"), id);
    }
    call<PlaylistDetail>(QStringLiteral("createPlaylist"), parameters, context, SubsonicParser::parseCreatePlaylist, std::move(done));
}

void SubsonicClient::replacePlaylistSongs(const QString &playlistId, const QStringList &songIds, QObject *context, Callback<PlaylistDetail> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("playlistId"), playlistId);
    for (const QString &id : songIds) {
        parameters.addQueryItem(QStringLiteral("songId"), id);
    }
    call<PlaylistDetail>(QStringLiteral("createPlaylist"), parameters, context, SubsonicParser::parseCreatePlaylist, std::move(done));
}

void SubsonicClient::updatePlaylist(const QString &playlistId,
                                    const std::optional<QString> &name,
                                    const std::optional<bool> &isPublic,
                                    const QStringList &songIdsToAdd,
                                    const QList<int> &songIndexesToRemove,
                                    QObject *context,
                                    Callback<void> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("playlistId"), playlistId);
    if (name.has_value()) {
        parameters.addQueryItem(QStringLiteral("name"), *name);
    }
    if (isPublic.has_value()) {
        parameters.addQueryItem(QStringLiteral("public"), *isPublic ? QStringLiteral("true") : QStringLiteral("false"));
    }
    for (const QString &id : songIdsToAdd) {
        parameters.addQueryItem(QStringLiteral("songIdToAdd"), id);
    }
    for (int index : songIndexesToRemove) {
        parameters.addQueryItem(QStringLiteral("songIndexToRemove"), QString::number(index));
    }
    sendAction(QStringLiteral("updatePlaylist"), parameters, context, std::move(done));
}

void SubsonicClient::deletePlaylist(const QString &playlistId, QObject *context, Callback<void> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), playlistId);
    sendAction(QStringLiteral("deletePlaylist"), parameters, context, std::move(done));
}

void SubsonicClient::getStarred(QObject *context, Callback<StarredItems> done)
{
    call<StarredItems>(QStringLiteral("getStarred2"), {}, context, SubsonicParser::parseStarred, std::move(done));
}

void SubsonicClient::search(const QString &query, int count, QObject *context, Callback<SearchResults> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("query"), query);
    const QString countText = QString::number(count);
    parameters.addQueryItem(QStringLiteral("artistCount"), countText);
    parameters.addQueryItem(QStringLiteral("albumCount"), countText);
    parameters.addQueryItem(QStringLiteral("songCount"), countText);
    call<SearchResults>(QStringLiteral("search3"), parameters, context, SubsonicParser::parseSearchResults, std::move(done));
}

void SubsonicClient::getSimilarSongs(const QString &id, int count, QObject *context, Callback<QList<Song>> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), id);
    parameters.addQueryItem(QStringLiteral("count"), QString::number(count));
    call<QList<Song>>(QStringLiteral("getSimilarSongs2"), parameters, context, SubsonicParser::parseSimilarSongs, std::move(done));
}

void SubsonicClient::getArtistInfo(const QString &artistId, int count, QObject *context, Callback<ArtistInfo> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), artistId);
    parameters.addQueryItem(QStringLiteral("count"), QString::number(count));
    call<ArtistInfo>(QStringLiteral("getArtistInfo2"), parameters, context, SubsonicParser::parseArtistInfo, std::move(done));
}

void SubsonicClient::getSong(const QString &songId, QObject *context, Callback<Song> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    call<Song>(QStringLiteral("getSong"), parameters, context, SubsonicParser::parseSongResponse, std::move(done));
}

void SubsonicClient::getRandomSongs(int size, QObject *context, Callback<QList<Song>> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("size"), QString::number(qBound(1, size, kMaxRandomSongs)));
    call<QList<Song>>(QStringLiteral("getRandomSongs"), parameters, context, SubsonicParser::parseRandomSongs, std::move(done));
}

void SubsonicClient::getLyricsBySongId(const QString &songId, QObject *context, Callback<QList<StructuredLyrics>> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    parameters.addQueryItem(QStringLiteral("enhanced"), QStringLiteral("true"));
    call<QList<StructuredLyrics>>(QStringLiteral("getLyricsBySongId"), parameters, context, SubsonicParser::parseLyricsList, std::move(done));
}

void SubsonicClient::getLyrics(const QString &artist, const QString &title, QObject *context, Callback<QString> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("artist"), artist);
    parameters.addQueryItem(QStringLiteral("title"), title);
    call<QString>(QStringLiteral("getLyrics"), parameters, context, SubsonicParser::parseLyrics, std::move(done));
}

void SubsonicClient::getOpenSubsonicExtensions(QObject *context, Callback<ServerCapabilities> done)
{
    call<ServerCapabilities>(QStringLiteral("getOpenSubsonicExtensions"), {}, context, SubsonicParser::parseCapabilities, std::move(done));
}

void SubsonicClient::detectCapabilities(QObject *context, std::function<void()> done)
{
    getOpenSubsonicExtensions(context, [this, done = std::move(done)](ApiResult<ServerCapabilities> result) {
        if (result.ok()) {
            m_capabilities = result.value();
            m_capabilitiesDetected = true;
        } else if (!result.error().isConnectionFailure() && result.error().kind != ApiError::Kind::Offline) {
            // The server answered and does not know the call: it has no extensions. A server that cannot be reached says nothing.
            m_capabilities = ServerCapabilities();
            m_capabilitiesDetected = true;
        }
        done();
    });
}

void SubsonicClient::getPlayQueue(QObject *context, Callback<ServerPlayQueue> done)
{
    if (m_capabilities.indexBasedQueue) {
        call<ServerPlayQueue>(QStringLiteral("getPlayQueueByIndex"), {}, context, SubsonicParser::parsePlayQueueByIndex, std::move(done));
    } else {
        call<ServerPlayQueue>(QStringLiteral("getPlayQueue"), {}, context, SubsonicParser::parsePlayQueue, std::move(done));
    }
}

void SubsonicClient::savePlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    for (const QString &id : songIds) {
        parameters.addQueryItem(QStringLiteral("id"), id);
    }
    if (!songIds.isEmpty()) {
        const int index = qBound(0, currentIndex, static_cast<int>(songIds.size()) - 1);
        if (m_capabilities.indexBasedQueue) {
            parameters.addQueryItem(QStringLiteral("currentIndex"), QString::number(index));
        } else {
            parameters.addQueryItem(QStringLiteral("current"), songIds.at(index));
        }
        parameters.addQueryItem(QStringLiteral("position"), QString::number(positionMs));
    }
    sendAction(m_capabilities.indexBasedQueue ? QStringLiteral("savePlayQueueByIndex") : QStringLiteral("savePlayQueue"), parameters, context, std::move(done));
}

void SubsonicClient::sendAction(const QString &endpoint, const QUrlQuery &parameters, QObject *context, Callback<Nothing> done)
{
    send(
        endpoint,
        parameters,
        context,
        [done = std::move(done)](ApiResult<QJsonObject> envelope) {
            if (!envelope.ok()) {
                done(envelope.error());
                return;
            }
            done(Nothing());
        },
        SendOptions{m_capabilities.formPost});
}

void SubsonicClient::scrobble(const QString &songId, qint64 playedAtMs, bool submission, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    parameters.addQueryItem(QStringLiteral("time"), QString::number(playedAtMs));
    parameters.addQueryItem(QStringLiteral("submission"), submission ? QStringLiteral("true") : QStringLiteral("false"));
    sendAction(QStringLiteral("scrobble"), parameters, context, std::move(done));
}

void SubsonicClient::setStarred(ItemKind kind, const QString &id, bool starred, QObject *context, Callback<Nothing> done)
{
    // A song is a file. An album and an artist have their own arguments, for clients that browse by tags.
    QString argument = QStringLiteral("id");
    switch (kind) {
    case ItemKind::Song:
        break;
    case ItemKind::Album:
        argument = QStringLiteral("albumId");
        break;
    case ItemKind::Artist:
        argument = QStringLiteral("artistId");
        break;
    }
    QUrlQuery parameters;
    parameters.addQueryItem(argument, id);
    sendAction(starred ? QStringLiteral("star") : QStringLiteral("unstar"), parameters, context, std::move(done));
}

void SubsonicClient::setRating(const QString &songId, int rating, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    parameters.addQueryItem(QStringLiteral("rating"), QString::number(qBound(0, rating, 5)));
    sendAction(QStringLiteral("setRating"), parameters, context, std::move(done));
}

void SubsonicClient::getBookmarks(QObject *context, Callback<QList<Bookmark>> done)
{
    call<QList<Bookmark>>(QStringLiteral("getBookmarks"), {}, context, SubsonicParser::parseBookmarks, std::move(done));
}

void SubsonicClient::createBookmark(const QString &songId, qint64 positionMs, const QString &comment, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    parameters.addQueryItem(QStringLiteral("position"), QString::number(std::max<qint64>(0, positionMs)));
    if (!comment.isEmpty()) {
        parameters.addQueryItem(QStringLiteral("comment"), comment);
    }
    sendAction(QStringLiteral("createBookmark"), parameters, context, std::move(done));
}

void SubsonicClient::deleteBookmark(const QString &songId, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), songId);
    sendAction(QStringLiteral("deleteBookmark"), parameters, context, std::move(done));
}

void SubsonicClient::getInternetRadioStations(QObject *context, Callback<QList<InternetRadioStation>> done)
{
    call<QList<InternetRadioStation>>(QStringLiteral("getInternetRadioStations"), {}, context, SubsonicParser::parseInternetRadioStations, std::move(done));
}

void SubsonicClient::createInternetRadioStation(const QString &name,
                                                const QString &streamUrl,
                                                const QString &homePageUrl,
                                                QObject *context,
                                                Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("streamUrl"), streamUrl);
    parameters.addQueryItem(QStringLiteral("name"), name);
    if (!homePageUrl.isEmpty()) {
        parameters.addQueryItem(QStringLiteral("homepageUrl"), homePageUrl);
    }
    sendAction(QStringLiteral("createInternetRadioStation"), parameters, context, std::move(done));
}

void SubsonicClient::updateInternetRadioStation(const QString &id,
                                                const QString &name,
                                                const QString &streamUrl,
                                                const QString &homePageUrl,
                                                QObject *context,
                                                Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), id);
    parameters.addQueryItem(QStringLiteral("streamUrl"), streamUrl);
    parameters.addQueryItem(QStringLiteral("name"), name);
    if (!homePageUrl.isEmpty()) {
        parameters.addQueryItem(QStringLiteral("homepageUrl"), homePageUrl);
    }
    sendAction(QStringLiteral("updateInternetRadioStation"), parameters, context, std::move(done));
}

void SubsonicClient::deleteInternetRadioStation(const QString &id, QObject *context, Callback<Nothing> done)
{
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("id"), id);
    sendAction(QStringLiteral("deleteInternetRadioStation"), parameters, context, std::move(done));
}
} // namespace Araeplay
