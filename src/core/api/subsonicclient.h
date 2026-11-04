// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/records.h"
#include "core/api/serverprofile.h"

#include <QJsonObject>
#include <QObject>
#include <QUrlQuery>

#include <functional>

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
    using Callback = std::function<void(ApiResult<T>)>;

    /// The largest page size that Navidrome accepts for getAlbumList2.
    static constexpr int kMaxAlbumPageSize = 500;

    SubsonicClient(const ServerProfile &profile, const QString &password, HttpTransport *transport, QObject *parent = nullptr);

    const ServerProfile &profile() const
    {
        return m_profile;
    }

    /// The signed URL of an endpoint. Each call makes a new salt.
    QUrl requestUrl(const QString &endpoint, const QUrlQuery &parameters = {}) const;

    /// The signed URL of a cover art image. A size of zero asks for the original size.
    QUrl coverArtUrl(const QString &coverArtId, int size = 0) const;

    void ping(QObject *context, Callback<ServerInfo> done);
    void getScanStatus(QObject *context, Callback<ScanStatus> done);
    void getArtists(QObject *context, Callback<QList<Artist>> done);
    /// type is a getAlbumList2 type such as "alphabeticalByName". size is at most kMaxAlbumPageSize.
    void getAlbumList(const QString &type, int size, int offset, QObject *context, Callback<QList<Album>> done);
    void getAlbum(const QString &albumId, QObject *context, Callback<AlbumDetail> done);
    void getGenres(QObject *context, Callback<QList<Genre>> done);
    void getPlaylists(QObject *context, Callback<QList<Playlist>> done);
    void getPlaylist(const QString &playlistId, QObject *context, Callback<PlaylistDetail> done);
    void getStarred(QObject *context, Callback<StarredItems> done);

private:
    using EnvelopeCallback = std::function<void(ApiResult<QJsonObject>)>;
    void send(const QString &endpoint, const QUrlQuery &parameters, QObject *context, EnvelopeCallback done);

    template<typename T>
    void call(const QString &endpoint,
              const QUrlQuery &parameters,
              QObject *context,
              ApiResult<T> (*parse)(const QJsonObject &),
              Callback<T> done);

    ServerProfile m_profile;
    QString m_password;
    HttpTransport *m_transport;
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
