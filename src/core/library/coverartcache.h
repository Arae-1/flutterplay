// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/subsonicclient.h"

#include <QByteArray>
#include <QHash>
#include <QObject>
#include <QPointer>

#include <functional>

namespace Araeplay
{
/// Loads cover art from the server and keeps the files in a cache directory.
/// The cache has one file for each pair of cover art id and size. The files hold the image as the server sent it.
///
/// The class does not limit the size of the directory yet.
/// Use the class on the thread of the network access manager (the main thread). It is not thread safe.
class CoverArtCache : public QObject
{
    Q_OBJECT

public:
    using Callback = std::function<void(ApiResult<QByteArray>)>;

    /// The client makes the signed URLs. The cache directory is created when needed.
    CoverArtCache(SubsonicClient *client, HttpTransport *transport, const QString &cacheDirectory, QObject *parent = nullptr);

    /// Give the image data for a cover art id. A size of zero asks for the original size.
    /// Requests for the same id and size at the same time share one download.
    void request(const QString &coverArtId, int size, QObject *context, Callback done);

    /// The path of the cache file for an id and a size.
    QString cachePath(const QString &coverArtId, int size) const;

private:
    struct Waiter {
        QPointer<QObject> context; ///< Null after the context object is deleted.
        Callback done;
    };

    void download(const QString &coverArtId, int size, const QString &key);
    void finish(const QString &key, const ApiResult<QByteArray> &result);

    SubsonicClient *m_client;
    HttpTransport *m_transport;
    QString m_directory;
    QHash<QString, QList<Waiter>> m_waiting;
};
} // namespace Araeplay
