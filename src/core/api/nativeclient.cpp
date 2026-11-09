// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/nativeclient.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QUrlQuery>

namespace Araeplay
{
namespace
{
// The header carries the JWT with the prefix "Bearer " in a request.
// An answer carries the refreshed JWT without the prefix. Qt compares header names without case.
const QByteArray kAuthorizationHeader = QByteArrayLiteral("X-ND-Authorization");
const QByteArray kBearerPrefix = QByteArrayLiteral("Bearer ");
const QByteArray kTotalCountHeader = QByteArrayLiteral("X-Total-Count");
} // namespace

NativeClient::NativeClient(const ServerProfile &profile, const QString &password, HttpTransport *transport, QObject *parent)
    : QObject(parent)
    , m_profile(profile)
    , m_password(password)
    , m_transport(transport)
{
}

void NativeClient::login(QObject *context, Callback<QString> done)
{
    QJsonObject body;
    body.insert(QStringLiteral("username"), m_profile.userName);
    body.insert(QStringLiteral("password"), m_password);

    const QUrl url = HttpTransport::appendPath(m_profile.baseUrl, QStringLiteral("auth/login"));
    QNetworkReply *reply = m_transport->postJson(HttpTransport::makeRequest(url), QJsonDocument(body).toJson(QJsonDocument::Compact));
    connect(reply, &QNetworkReply::finished, context, [this, reply, done = std::move(done)]() {
        const ApiResult<QByteArray> answer = m_transport->takeApiBody(reply);
        if (!answer.ok()) {
            m_token.clear();
            done(answer.error());
            return;
        }
        const QString token = QJsonDocument::fromJson(answer.value()).object().value(QStringLiteral("token")).toString();
        if (token.isEmpty()) {
            m_token.clear();
            done(ApiError{ApiError::Kind::Parse, QStringLiteral("The login answer has no token."), 0});
            return;
        }
        m_token = token;
        done(token);
    });
}

QUrl NativeClient::listUrl(const NativeListRequest &request) const
{
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("_start"), QString::number(request.start));
    query.addQueryItem(QStringLiteral("_end"), QString::number(request.end));
    if (!request.sort.isEmpty()) {
        query.addQueryItem(QStringLiteral("_sort"), request.sort);
        query.addQueryItem(QStringLiteral("_order"), request.descending ? QStringLiteral("DESC") : QStringLiteral("ASC"));
    }
    for (const auto &filter : request.filters) {
        query.addQueryItem(filter.first, filter.second);
    }
    QUrl url = HttpTransport::appendPath(m_profile.baseUrl, QStringLiteral("api/") + request.resource);
    url.setQuery(query);
    return url;
}

void NativeClient::list(const NativeListRequest &request, QObject *context, Callback<NativePage> done)
{
    if (isLoggedIn()) {
        sendList(request, true, context, std::move(done));
        return;
    }
    login(context, [this, request, context, done = std::move(done)](ApiResult<QString> token) mutable {
        if (!token.ok()) {
            done(token.error());
            return;
        }
        sendList(request, false, context, std::move(done));
    });
}

void NativeClient::sendList(const NativeListRequest &request, bool mayLoginAgain, QObject *context, Callback<NativePage> done)
{
    QNetworkRequest httpRequest = HttpTransport::makeRequest(listUrl(request));
    httpRequest.setRawHeader(kAuthorizationHeader, kBearerPrefix + m_token.toUtf8());

    QNetworkReply *reply = m_transport->get(httpRequest);
    connect(reply, &QNetworkReply::finished, context, [this, reply, request, mayLoginAgain, context, done = std::move(done)]() mutable {
        const QByteArray refreshedToken = reply->rawHeader(kAuthorizationHeader);
        const QByteArray totalHeader = reply->rawHeader(kTotalCountHeader);

        const ApiResult<QByteArray> answer = m_transport->takeApiBody(reply);
        if (!answer.ok()) {
            if (answer.error().kind == ApiError::Kind::Auth && mayLoginAgain) {
                m_token.clear();
                login(context, [this, request, context, done = std::move(done)](ApiResult<QString> token) mutable {
                    if (!token.ok()) {
                        done(token.error());
                        return;
                    }
                    sendList(request, false, context, std::move(done));
                });
                return;
            }
            done(answer.error());
            return;
        }
        if (!refreshedToken.isEmpty()) {
            m_token = QString::fromUtf8(refreshedToken.startsWith(kBearerPrefix) ? refreshedToken.mid(kBearerPrefix.size()) : refreshedToken).trimmed();
        }

        QJsonParseError jsonError;
        const QJsonDocument document = QJsonDocument::fromJson(answer.value(), &jsonError);
        if (!document.isArray()) {
            done(ApiError{ApiError::Kind::Parse, QStringLiteral("The answer is not a JSON array (%1).").arg(jsonError.errorString()), 0});
            return;
        }
        NativePage page;
        page.items = document.array();
        bool hasTotal = false;
        const int total = totalHeader.toInt(&hasTotal);
        page.totalCount = hasTotal ? total : -1;
        done(page);
    });
}
} // namespace Araeplay
