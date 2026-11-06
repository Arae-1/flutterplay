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
const char *const kCertificateDetailProperty = "araeplayCertificateDetail";

/// True when the text of a failed handshake shows that the peer did not answer with TLS. OpenSSL gives these texts when the
/// first bytes of the answer are not a TLS record, for example the text of an HTTP error.
bool showsPlainPeer(const QString &text)
{
    for (const char *reason : {"wrong version number", "packet length too long", "unknown protocol", "http request"}) {
        if (text.contains(QLatin1String(reason), Qt::CaseInsensitive)) {
            return true;
        }
    }
    return false;
}

/// True when the server answered a plain HTTP request on a TLS port. The servers that do this give an HTTP 400 with a text
/// about the request and HTTPS, for example "Client sent an HTTP request to an HTTPS server." (Go) or
/// "The plain HTTP request was sent to HTTPS port" (nginx).
bool isPlainRequestOnTlsPort(int status, const QByteArray &body)
{
    return status == 400 && body.contains("HTTP request") && body.contains("HTTPS");
}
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
        if (!errors.isEmpty()) {
            reply->setProperty(kCertificateDetailProperty, errors.first().errorString());
        }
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
        // Qt reports the reasons of a certificate in a signal. Without it, the handshake failed for another reason.
        const QString certificate = reply->property(kCertificateDetailProperty).toString();
        if (!certificate.isEmpty()) {
            return ApiError{ApiError::Kind::Certificate, certificate, 0};
        }
        const bool plainPeer = showsPlainPeer(reply->errorString()) && reply->url().scheme() == QLatin1String("https");
        return ApiError{plainPeer ? ApiError::Kind::NotTls : ApiError::Kind::TlsFailed, reply->errorString(), 0};
    }
    if (reply->url().scheme() == QLatin1String("http") && isPlainRequestOnTlsPort(status, reply->readAll())) {
        return ApiError{ApiError::Kind::NeedsTls, reply->errorString(), status};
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
