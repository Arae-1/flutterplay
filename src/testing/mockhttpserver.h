// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QList>
#include <QMap>
#include <QObject>
#include <QPair>
#include <QUrl>
#include <QUrlQuery>

#include <functional>
#include <memory>

class QTcpServer;
class QTcpSocket;

namespace Flutterplay::Testing
{
struct MockRequest {
    QByteArray method;
    QString path;
    QUrlQuery query;
    QMap<QByteArray, QByteArray> headers; ///< The keys are in lower case.
    QByteArray body;
};

struct MockResponse {
    int status = 200;
    QByteArray body;
    QByteArray contentType = "application/json";
    QList<QPair<QByteArray, QByteArray>> headers;
    int delayMs = 0; ///< The server waits this long before it sends the answer.
    /// The answer has no "Content-Length". The body goes out in chunks ("Transfer-Encoding: chunked"), like the stream of a
    /// server that transcodes. The answer is not seekable.
    bool unsized = false;
    /// The rate of the body in bytes each second. 0 sends the whole body at once. A sized answer keeps its "Content-Length".
    int bytesPerSecond = 0;
    /// The server sends only this many bytes of the body and then closes the connection. A sized answer keeps the "Content-Length" of
    /// the whole body. An unsized answer ends without the last chunk. So the client sees a transfer that stopped too soon. -1 sends all.
    int cutBodyAfter = -1;
};

/// A small HTTP server on the loopback interface for tests. It handles one request for each connection.
/// With TLS it uses the self-signed test certificate from the testing resources.
class MockHttpServer : public QObject
{
    Q_OBJECT

public:
    using Handler = std::function<MockResponse(const MockRequest &)>;

    explicit MockHttpServer(bool useTls = false, QObject *parent = nullptr);
    ~MockHttpServer() override;

    /// Start to listen on a free port. Return false on failure.
    bool start();

    /// Stop to listen. A later request to the address fails with "connection refused". The connections that are open end. The address stays the same for a new start.
    void stop();

    /// The base address of the server, for example "http://127.0.0.1:41234".
    QUrl url() const;

    void setHandler(Handler handler);

    /// All requests that the server has received, in order.
    QList<MockRequest> requests() const
    {
        return m_requests;
    }

    void clearRequests()
    {
        m_requests.clear();
    }

private:
    void acceptConnection();
    void readFrom(QTcpSocket *socket, QByteArray *buffer);
    /// Send an unsized answer in chunks at the rate of the response. The socket closes at the end.
    /// Send the head and then the body at a fixed rate. The socket closes at the end.
    static void sendSlowly(QTcpSocket *socket, const QByteArray &head, const QByteArray &body, int bytesPerSecond);
    static void sendUnsized(QTcpSocket *socket, const MockResponse &response);
    static bool parseRequest(const QByteArray &buffer, MockRequest *request);

    bool m_useTls;
    QTcpServer *m_server = nullptr;
    quint16 m_port = 0;
    Handler m_handler;
    QList<MockRequest> m_requests;
};
} // namespace Flutterplay::Testing
