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

void SubsonicClient::send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done)
{
    QNetworkReply *reply = m_transport->get(HttpTransport::makeRequest(requestUrl(endpoint, parameters)));
    connect(reply, &QNetworkReply::finished, context, [reply, done = std::move(done)]() {
        const ApiResult<QByteArray> body = HttpTransport::takeBody(reply);
        if (!body.ok()) {
            done(body.error());
            return;
        }
        done(SubsonicParser::parseEnvelope(body.value()));
    });
}

void SubsonicClient::ping(QObject *context, Callback<ServerInfo> done)
{
    send(QStringLiteral("ping"), {}, context, [done = std::move(done)](ApiResult<QJsonObject> envelope) {
        if (!envelope.ok()) {
            done(envelope.error());
            return;
        }
        done(SubsonicParser::parseServerInfo(envelope.value()));
    });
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

void SubsonicClient::getStarred(QObject *context, Callback<StarredItems> done)
{
    call<StarredItems>(QStringLiteral("getStarred2"), {}, context, SubsonicParser::parseStarred, std::move(done));
}
} // namespace Araeplay
