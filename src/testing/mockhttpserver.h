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

namespace Araeplay::Testing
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
    static bool parseRequest(const QByteArray &buffer, MockRequest *request);

    bool m_useTls;
    QTcpServer *m_server = nullptr;
    Handler m_handler;
    QList<MockRequest> m_requests;
};
} // namespace Araeplay::Testing
