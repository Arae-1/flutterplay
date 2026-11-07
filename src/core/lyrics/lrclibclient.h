// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/lyrics/lyrics.h"

#include <QNetworkAccessManager>
#include <QObject>
#include <QUrl>

#include <functional>
#include <optional>

namespace Araeplay
{
/// Client for the service lrclib.net (GET /api/get).
///
/// Privacy: the client has its own network access manager. It never sends the address, the credentials, or a token of the
/// Navidrome server. A request holds only the artist, the title, the album, and the length of the song, and the User-Agent.
/// The client sends no cookies and follows no redirect: a redirect counts as a failure.
class LrclibClient : public QObject
{
    Q_OBJECT

public:
    struct Options {
        /// The base address of the service. Tests replace it with the address of a local server.
        QUrl baseUrl{QStringLiteral("https://lrclib.net")};
        /// The client refuses an address that is not https. Only tests set this to true.
        bool allowPlainHttp = false;
        /// The text of the header User-Agent, for example "araeplay/1.0".
        QString userAgent{QStringLiteral("araeplay")};
        int timeoutMs = 8000;
    };

    struct Query {
        QString artist;
        QString title;
        QString album;
        qint64 durationMs = 0;
    };

    enum class Status {
        Found, ///< The service has lyrics.
        NotFound, ///< The service has no lyrics for the song (HTTP 404, or a record without lyrics).
        Failed, ///< Network error, time-out, a redirect, an HTTP error, or an answer that is not valid.
    };
    struct Result {
        Status status = Status::Failed;
        Lyrics lyrics; ///< Valid when the status is Found.
    };
    using Callback = std::function<void(Result)>;

    explicit LrclibClient(const Options &options, QObject *parent = nullptr);

    /// The request address for a query, for tests.
    QUrl requestUrl(const Query &query) const;

    /// Ask for the lyrics of a song. The callback does not run when the context object is deleted before the answer comes.
    void get(const Query &query, QObject *context, Callback done);

private:
    Options m_options;
    QNetworkAccessManager m_manager;
};
} // namespace Araeplay
