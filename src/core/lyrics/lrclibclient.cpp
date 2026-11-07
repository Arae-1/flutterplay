// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lrclibclient.h"

#include "core/lyrics/lrcparser.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QUrlQuery>

#include <cmath>

namespace Araeplay
{
namespace
{
/// The service accepts a length from 1 to 3600 seconds.
constexpr int kMaxDurationSeconds = 3600;

LrclibClient::Result parseRecord(const QByteArray &body)
{
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(body, &error);
    if (error.error != QJsonParseError::NoError || !document.isObject()) {
        return {LrclibClient::Status::Failed, {}};
    }
    const QJsonObject record = document.object();
    if (record.value(QStringLiteral("instrumental")).toBool()) {
        return {LrclibClient::Status::NotFound, {}};
    }
    // The synced lyrics are better. A text without a valid time stamp falls back to the plain text.
    Lyrics lyrics;
    lyrics.source = Lyrics::Source::Lrclib;
    lyrics.lines = parseLrc(record.value(QStringLiteral("syncedLyrics")).toString());
    if (!lyrics.lines.isEmpty()) {
        lyrics.synced = true;
        return {LrclibClient::Status::Found, lyrics};
    }
    lyrics.lines = splitPlainLyrics(record.value(QStringLiteral("plainLyrics")).toString());
    if (!lyrics.lines.isEmpty()) {
        return {LrclibClient::Status::Found, lyrics};
    }
    return {LrclibClient::Status::NotFound, {}};
}
} // namespace

LrclibClient::LrclibClient(const Options &options, QObject *parent)
    : QObject(parent)
    , m_options(options)
{
    m_manager.setCookieJar(nullptr);
}

QUrl LrclibClient::requestUrl(const Query &query) const
{
    QUrl url = m_options.baseUrl;
    QString path = url.path();
    while (path.endsWith(QLatin1Char('/'))) {
        path.chop(1);
    }
    url.setPath(path + QStringLiteral("/api/get"));
    QUrlQuery parameters;
    parameters.addQueryItem(QStringLiteral("artist_name"), query.artist);
    parameters.addQueryItem(QStringLiteral("track_name"), query.title);
    if (!query.album.isEmpty()) {
        parameters.addQueryItem(QStringLiteral("album_name"), query.album);
    }
    const int seconds = static_cast<int>(std::lround(query.durationMs / 1000.0));
    if (seconds >= 1 && seconds <= kMaxDurationSeconds) {
        parameters.addQueryItem(QStringLiteral("duration"), QString::number(seconds));
    }
    url.setQuery(parameters);
    return url;
}

void LrclibClient::get(const Query &query, QObject *context, Callback done)
{
    const QUrl url = requestUrl(query);
    if (query.artist.isEmpty() || query.title.isEmpty() || (!m_options.allowPlainHttp && url.scheme() != QLatin1String("https"))) {
        QMetaObject::invokeMethod(
            context,
            [done = std::move(done)]() {
                done({Status::Failed, {}});
            },
            Qt::QueuedConnection);
        return;
    }
    QNetworkRequest request(url);
    request.setTransferTimeout(m_options.timeoutMs);
    request.setHeader(QNetworkRequest::UserAgentHeader, m_options.userAgent);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    QNetworkReply *reply = m_manager.get(request);
    connect(reply, &QNetworkReply::finished, reply, &QObject::deleteLater);
    connect(reply, &QNetworkReply::finished, context, [reply, done = std::move(done)]() {
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (status == 404) {
            done({Status::NotFound, {}});
        } else if (reply->error() != QNetworkReply::NoError || status != 200) {
            done({Status::Failed, {}});
        } else {
            done(parseRecord(reply->readAll()));
        }
    });
}
} // namespace Araeplay
