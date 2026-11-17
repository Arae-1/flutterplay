// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"

#include "core/api/redaction.h"

#include <QMetaObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QSslError>

namespace Araeplay
{
namespace
{
constexpr int kTransferTimeoutMs = 20'000;
const char *const kCertificateDetailProperty = "araeplayCertificateDetail";
const char *const kBlockedProperty = "araeplayBlocked";

/// The reply of a request that the gate stopped. It has no network access. It fails and finishes in the next turn of the event loop,
/// so the caller can connect to its signals after the call returns, as it does for a real reply.
class BlockedReply : public QNetworkReply
{
public:
    explicit BlockedReply(const QNetworkRequest &request)
    {
        setRequest(request);
        setUrl(request.url());
        setOpenMode(QIODevice::ReadOnly);
        setProperty(kBlockedProperty, true);
        // The text has no address, because the address of a request holds the login token.
        setError(QNetworkReply::ProtocolUnknownError, QStringLiteral("The application is in offline mode."));
        QMetaObject::invokeMethod(
            this,
            [this]() {
                setFinished(true);
                Q_EMIT errorOccurred(error());
                Q_EMIT finished();
            },
            Qt::QueuedConnection);
    }

    void abort() override
    {
    }

protected:
    qint64 readData(char *, qint64) override
    {
        return -1;
    }
};

/// The error text of Qt without the secrets. The text of Qt for a failed request can hold the full address, with the login token.
QString errorTextOf(const QNetworkReply *reply)
{
    return redactText(reply->errorString());
}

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

QNetworkRequest HttpTransport::makeRequest(const QUrl &url, int timeoutMs)
{
    QNetworkRequest request(url);
    request.setTransferTimeout(timeoutMs > 0 ? timeoutMs : kTransferTimeoutMs);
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

QNetworkReply *HttpTransport::get(const QNetworkRequest &request, Gate gate)
{
    QNetworkReply *reply = m_blocked && gate == Gate::Respect ? new BlockedReply(request) : m_manager->get(request);
    prepareReply(reply);
    return reply;
}

QNetworkReply *HttpTransport::postJson(QNetworkRequest request, const QByteArray &body, Gate gate)
{
    request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
    QNetworkReply *reply = m_blocked && gate == Gate::Respect ? new BlockedReply(request) : m_manager->post(request, body);
    prepareReply(reply);
    return reply;
}

QNetworkReply *HttpTransport::postForm(QNetworkRequest request, const QByteArray &body, Gate gate)
{
    request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/x-www-form-urlencoded"));
    QNetworkReply *reply = m_blocked && gate == Gate::Respect ? new BlockedReply(request) : m_manager->post(request, body);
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

ApiResult<QByteArray> HttpTransport::takeApiBody(QNetworkReply *reply) const
{
    ApiResult<QByteArray> result = takeBody(reply);
    if (m_observer) {
        m_observer(result.ok() ? ApiError() : result.error());
    }
    return result;
}

ApiResult<QByteArray> HttpTransport::takeBody(QNetworkReply *reply)
{
    if (reply->property(kBlockedProperty).toBool()) {
        return ApiError{ApiError::Kind::Offline, QStringLiteral("The application is in offline mode."), 0};
    }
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
        return ApiError{plainPeer ? ApiError::Kind::NotTls : ApiError::Kind::TlsFailed, errorTextOf(reply), 0};
    }
    if (reply->url().scheme() == QLatin1String("http") && isPlainRequestOnTlsPort(status, reply->readAll())) {
        return ApiError{ApiError::Kind::NeedsTls, errorTextOf(reply), status};
    }
    if (status == 401 || status == 403 || networkError == QNetworkReply::AuthenticationRequiredError) {
        return ApiError{ApiError::Kind::Auth, errorTextOf(reply), status};
    }
    if (status != 0) {
        return ApiError{ApiError::Kind::Http, errorTextOf(reply), status};
    }
    return ApiError{ApiError::Kind::Network, errorTextOf(reply), static_cast<int>(networkError)};
}
} // namespace Araeplay
