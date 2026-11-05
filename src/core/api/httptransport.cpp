// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"

#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QSslError>

namespace Araeplay
{
namespace
{
constexpr int kTransferTimeoutMs = 20'000;
const char *const kTlsDetailProperty = "araeplayTlsDetail";
} // namespace

HttpTransport::HttpTransport(QNetworkAccessManager *manager)
    : m_manager(manager)
{
}

QNetworkRequest HttpTransport::makeRequest(const QUrl &url)
{
    QNetworkRequest request(url);
    request.setTransferTimeout(kTransferTimeoutMs);
    request.setHeader(QNetworkRequest::UserAgentHeader, QStringLiteral("araeplay"));
    return request;
}

QUrl HttpTransport::appendPath(const QUrl &base, const QString &path)
{
    QUrl url = base;
    QString basePath = url.path();
    while (basePath.endsWith(QLatin1Char('/'))) {
        basePath.chop(1);
    }
    url.setPath(basePath + QLatin1Char('/') + path);
    return url;
}

QNetworkReply *HttpTransport::get(const QNetworkRequest &request)
{
    QNetworkReply *reply = m_manager->get(request);
    prepareReply(reply);
    return reply;
}

QNetworkReply *HttpTransport::postJson(QNetworkRequest request, const QByteArray &body)
{
    request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
    QNetworkReply *reply = m_manager->post(request, body);
    prepareReply(reply);
    return reply;
}

QNetworkReply *HttpTransport::postForm(QNetworkRequest request, const QByteArray &body)
{
    request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/x-www-form-urlencoded"));
    QNetworkReply *reply = m_manager->post(request, body);
    prepareReply(reply);
    return reply;
}

void HttpTransport::prepareReply(QNetworkReply *reply)
{
    // The reply goes away after all slots of the finished signal have run, also when a context object was deleted.
    QObject::connect(reply, &QNetworkReply::finished, reply, &QObject::deleteLater);

    // The reply stops after this signal because the code does not call ignoreSslErrors.
    // The text is kept so that the user can see why the connection failed.
    QObject::connect(reply, &QNetworkReply::sslErrors, reply, [reply](const QList<QSslError> &errors) {
        QStringList lines;
        for (const QSslError &error : errors) {
            lines.append(error.errorString());
        }
        reply->setProperty(kTlsDetailProperty, lines.join(QLatin1String("; ")));
    });
}

ApiResult<QByteArray> HttpTransport::takeBody(QNetworkReply *reply)
{
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    const QNetworkReply::NetworkError networkError = reply->error();

    if (networkError == QNetworkReply::NoError) {
        return reply->readAll();
    }
    if (networkError == QNetworkReply::SslHandshakeFailedError) {
        QString detail = reply->property(kTlsDetailProperty).toString();
        if (detail.isEmpty()) {
            detail = reply->errorString();
        }
        return ApiError{ApiError::Kind::Tls, detail, 0};
    }
    if (status == 401 || status == 403 || networkError == QNetworkReply::AuthenticationRequiredError) {
        return ApiError{ApiError::Kind::Auth, reply->errorString(), status};
    }
    if (status != 0) {
        return ApiError{ApiError::Kind::Http, reply->errorString(), status};
    }
    return ApiError{ApiError::Kind::Network, reply->errorString(), static_cast<int>(networkError)};
}
} // namespace Araeplay
