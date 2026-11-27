// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <optional>
#include <utility>

namespace Flutterplay
{
/// The reason that an API call failed.
struct ApiError {
    enum class Kind {
        None,
        Network, ///< No connection, a time-out, or a refused connection.
        Certificate, ///< The certificate of the server is not valid. The detail is the first reason that Qt gives.
        NotTls, ///< The address uses https, but the port does not speak TLS.
        TlsFailed, ///< The TLS handshake failed for another reason. The detail is the text of Qt.
        NeedsTls, ///< The address uses http, but the port speaks TLS.
        Http, ///< The server answered with an unexpected HTTP status.
        Auth, ///< The server refused the user name or the password.
        Server, ///< The server answered with an API error.
        Parse, ///< The answer is not in the expected format.
        Storage, ///< The local cache failed.
        Offline, ///< The application is in offline mode. The transport did not send the request.
    };

    Kind kind = Kind::None;
    /// The text of the error in English, as the server or Qt gives it. The user interface adds its own text.
    QString detail;
    /// The HTTP status or the API error code. Zero when not applicable.
    int code = 0;

    bool isError() const
    {
        return kind != Kind::None;
    }

    /// True when the request did not reach the server because of the connection: no route, a refused connection, a lost
    /// connection, or a time-out. An answer of the server is never a connection failure, also not an HTTP error status or an API
    /// error. A request that the application stopped or did not send (Offline) is none either. The offline mode counts these failures.
    bool isConnectionFailure() const
    {
        // The code of a network failure is the number of QNetworkReply::NetworkError. 5 is OperationCanceledError: the application
        // stopped the request itself.
        constexpr int kOperationCanceledError = 5;
        return kind == Kind::Network && code != kOperationCanceledError;
    }
};

/// The value of a call that returns no data, for example a call that only saves something.
struct Nothing {
};

/// The result of an API call: a value or an error.
template<typename T>
class ApiResult
{
public:
    ApiResult(T value)
        : m_value(std::move(value))
    {
    }

    ApiResult(ApiError error)
        : m_error(std::move(error))
    {
    }

    bool ok() const
    {
        return m_value.has_value();
    }

    /// The value. Call this only when ok() is true.
    const T &value() const
    {
        return *m_value;
    }

    T &value()
    {
        return *m_value;
    }

    const ApiError &error() const
    {
        return m_error;
    }

private:
    std::optional<T> m_value;
    ApiError m_error;
};
} // namespace Flutterplay
