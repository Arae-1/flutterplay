// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/coverartcache.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QNetworkReply>
#include <QSaveFile>

namespace Araeplay
{
CoverArtCache::CoverArtCache(SubsonicClient *client, HttpTransport *transport, const QString &cacheDirectory, QObject *parent)
    : QObject(parent)
    , m_client(client)
    , m_transport(transport)
    , m_directory(cacheDirectory)
{
}

QString CoverArtCache::cachePath(const QString &coverArtId, int size) const
{
    // The id comes from the server. A hash makes sure that it cannot name a path outside the cache directory.
    const QByteArray hash = QCryptographicHash::hash(coverArtId.toUtf8(), QCryptographicHash::Sha1).toHex();
    return m_directory + QLatin1Char('/') + QString::fromLatin1(hash) + QLatin1Char('_') + QString::number(size);
}

void CoverArtCache::setOfflineCovers(std::function<QString(const QString &coverArtId)> path)
{
    m_offlinePath = std::move(path);
}

QString CoverArtCache::offlineFile(const QString &coverArtId) const
{
    if (!m_offlinePath || coverArtId.isEmpty()) {
        return {};
    }
    const QString path = m_offlinePath(coverArtId);
    const QFileInfo info(path);
    return !path.isEmpty() && info.isFile() && info.size() > 0 ? path : QString();
}

QString CoverArtCache::existingFile(const QString &coverArtId, int size) const
{
    if (const QString offline = offlineFile(coverArtId); !offline.isEmpty()) {
        return offline;
    }
    const QString path = cachePath(coverArtId, size);
    const QFileInfo info(path);
    return info.isFile() && info.size() > 0 ? path : QString();
}

void CoverArtCache::request(const QString &coverArtId, int size, QObject *context, Callback done, bool useOfflineFile)
{
    if (coverArtId.isEmpty()) {
        // An album or a song can have no cover art. The server answers a request with an empty id with an error.
        QMetaObject::invokeMethod(
            context,
            [done = std::move(done)]() {
                done(ApiError{ApiError::Kind::Server, QStringLiteral("There is no cover art id."), 0});
            },
            Qt::QueuedConnection);
        return;
    }
    const QString key = cachePath(coverArtId, size);

    // The offline file first, and then the file of the cache. Both answer from the event loop.
    for (const QString &path : {useOfflineFile ? offlineFile(coverArtId) : QString(), key}) {
        if (path.isEmpty()) {
            continue;
        }
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly)) {
            continue;
        }
        const QByteArray data = file.readAll();
        if (!data.isEmpty()) {
            QMetaObject::invokeMethod(
                context,
                [done = std::move(done), data]() {
                    done(data);
                },
                Qt::QueuedConnection);
            return;
        }
    }
    const bool downloading = m_waiting.contains(key);
    m_waiting[key].append(Waiter{context, std::move(done)});
    if (!downloading) {
        download(coverArtId, size, key);
    }
}

void CoverArtCache::download(const QString &coverArtId, int size, const QString &key)
{
    QNetworkReply *reply = m_transport->get(HttpTransport::makeRequest(m_client->coverArtUrl(coverArtId, size)));
    connect(reply, &QNetworkReply::finished, this, [this, reply, key]() {
        const QString contentType = reply->header(QNetworkRequest::ContentTypeHeader).toString();
        const ApiResult<QByteArray> body = HttpTransport::takeBody(reply);
        if (!body.ok()) {
            finish(key, body.error());
            return;
        }
        // On an error the server answers with a JSON or XML document and the HTTP status 200.
        if (!contentType.startsWith(QLatin1String("image/")) || body.value().isEmpty()) {
            finish(key, ApiError{ApiError::Kind::Server, QStringLiteral("The server did not send an image (%1).").arg(contentType), 0});
            return;
        }
        if (QDir().mkpath(m_directory)) {
            QSaveFile file(key);
            if (file.open(QIODevice::WriteOnly)) {
                file.write(body.value());
                file.commit();
            }
        }
        finish(key, body.value());
    });
}

void CoverArtCache::finish(const QString &key, const ApiResult<QByteArray> &result)
{
    const QList<Waiter> waiters = m_waiting.take(key);
    for (const Waiter &waiter : waiters) {
        if (waiter.context) {
            waiter.done(result);
        }
    }
}
} // namespace Araeplay
