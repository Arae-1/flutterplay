// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"

#include <QByteArray>
#include <QNetworkRequest>
#include <QUrl>

class QNetworkAccessManager;
class QNetworkReply;

namespace Araeplay
{
/// Send requests through a network access manager and classify the failures.
/// The class does not own the manager.
class HttpTransport
{
public:
    explicit HttpTransport(QNetworkAccessManager *manager);

    QNetworkAccessManager *manager() const
    {
        return m_manager;
    }

    /// Start a GET request. The caller connects to the finished signal of the reply and calls takeBody.
    QNetworkReply *get(const QNetworkRequest &request);

    /// Start a POST request with a JSON body.
    QNetworkReply *postJson(QNetworkRequest request, const QByteArray &body);

    /// Start a POST request with a body in the format application/x-www-form-urlencoded.
    QNetworkReply *postForm(QNetworkRequest request, const QByteArray &body);

    /// A request for the URL with the standard settings (time-out and client name).
    static QNetworkRequest makeRequest(const QUrl &url);

    /// Read a finished reply. Return the body or the classified error. The transport deletes the reply later.
    static ApiResult<QByteArray> takeBody(QNetworkReply *reply);

    /// Append a path to the path of the base address. Example: base "https://host/nd", path "rest/ping".
    static QUrl appendPath(const QUrl &base, const QString &path);

private:
    void prepareReply(QNetworkReply *reply);

    QNetworkAccessManager *m_manager;
};
} // namespace Araeplay
