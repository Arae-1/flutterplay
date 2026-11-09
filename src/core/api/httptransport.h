// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"

#include <QByteArray>
#include <QNetworkRequest>
#include <QUrl>

#include <functional>

class QNetworkAccessManager;
class QNetworkReply;

namespace Araeplay
{
/// Send requests through a network access manager and classify the failures.
/// The class does not own the manager.
///
/// The gate: while the transport is blocked (the offline mode of the application), a request is not sent. The caller gets a reply
/// that fails at once, and takeBody() turns it into the error kind Offline. A request that has the mode Bypass goes through. Only the
/// health probe of the offline mode uses it. This is the one place that blocks the network.
class HttpTransport
{
public:
    enum class Gate {
        Respect, ///< The request does not go out while the transport is blocked.
        Bypass, ///< The request goes out also while the transport is blocked.
    };

    /// Told about the result of each API request that was read with takeApiBody(). The error has the kind None for a request that worked.
    using ApiObserver = std::function<void(const ApiError &)>;

    explicit HttpTransport(QNetworkAccessManager *manager);

    /// Block the requests or let them go out again.
    void setBlocked(bool blocked)
    {
        m_blocked = blocked;
    }
    bool isBlocked() const
    {
        return m_blocked;
    }

    /// Set the function that learns the result of each API request (not of a cover or a stream), or an empty function for none.
    void setApiObserver(ApiObserver observer)
    {
        m_observer = std::move(observer);
    }

    QNetworkAccessManager *manager() const
    {
        return m_manager;
    }

    /// Start a GET request. The caller connects to the finished signal of the reply and calls takeBody.
    QNetworkReply *get(const QNetworkRequest &request, Gate gate = Gate::Respect);

    /// Start a POST request with a JSON body.
    QNetworkReply *postJson(QNetworkRequest request, const QByteArray &body, Gate gate = Gate::Respect);

    /// Start a POST request with a body in the format application/x-www-form-urlencoded.
    QNetworkReply *postForm(QNetworkRequest request, const QByteArray &body, Gate gate = Gate::Respect);

    /// A request for the URL with the standard settings (time-out and client name). A "timeoutMs" above 0 replaces the standard time-out.
    static QNetworkRequest makeRequest(const QUrl &url, int timeoutMs = 0);

    /// Read a finished reply. Return the body or the classified error. The transport deletes the reply later.
    static ApiResult<QByteArray> takeBody(QNetworkReply *reply);

    /// Like takeBody() for the reply of an API request. The observer learns the result. The API clients use this function.
    /// The reads of covers and streams use takeBody(), so a slow cover or a slow stream never counts as a failure of the server.
    ApiResult<QByteArray> takeApiBody(QNetworkReply *reply) const;

    /// Append a path to the path of the base address. Example: base "https://host/nd", path "rest/ping".
    static QUrl appendPath(const QUrl &base, const QString &path);

private:
    void prepareReply(QNetworkReply *reply);

    QNetworkAccessManager *m_manager;
    bool m_blocked = false;
    ApiObserver m_observer;
};
} // namespace Araeplay
