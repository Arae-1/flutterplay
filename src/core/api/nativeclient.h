// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/serverprofile.h"

#include <QJsonArray>
#include <QList>
#include <QObject>
#include <QPair>

#include <functional>

namespace Araeplay
{
/// A page of a list from the Navidrome native API.
struct NativePage {
    QJsonArray items;
    int totalCount = -1; ///< From the X-Total-Count header. -1 when the header is missing.
};

/// A request for a list resource of the Navidrome native API.
struct NativeListRequest {
    QString resource; ///< For example "song". The request goes to "/api/<resource>".
    int start = 0; ///< Index of the first item.
    int end = 0; ///< Index after the last item. The page holds end - start items.
    QString sort; ///< Sort field. Empty for the default order of the server.
    bool descending = false;
    QList<QPair<QString, QString>> filters; ///< Filter fields as query parameters.
};

/// Client for the Navidrome native API (a react-admin style REST API).
/// The client logs in with the user name and the password and keeps the JWT.
/// It logs in again once when the server refuses the token. Do not start two calls at the same time.
class NativeClient : public QObject
{
    Q_OBJECT

public:
    template<typename T>
    using Callback = std::function<void(ApiResult<T>)>;

    NativeClient(const ServerProfile &profile, const QString &password, HttpTransport *transport, QObject *parent = nullptr);

    /// True when the client holds a token.
    bool isLoggedIn() const
    {
        return !m_token.isEmpty();
    }

    /// Log in with POST /auth/login. The result is the token.
    void login(QObject *context, Callback<QString> done);

    /// Read one page of a list. Log in first when there is no token.
    void list(const NativeListRequest &request, QObject *context, Callback<NativePage> done);

private:
    void sendList(const NativeListRequest &request, bool mayLoginAgain, QObject *context, Callback<NativePage> done);
    QUrl listUrl(const NativeListRequest &request) const;

    ServerProfile m_profile;
    QString m_password;
    HttpTransport *m_transport;
    QString m_token;
};
} // namespace Araeplay
