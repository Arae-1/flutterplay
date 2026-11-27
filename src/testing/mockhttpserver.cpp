// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/mockhttpserver.h"

#include <QFile>
#include <QSslCertificate>
#include <QSslConfiguration>
#include <QSslKey>
#include <QSslServer>
#include <QPointer>
#include <QTcpServer>
#include <QTimer>
#include <QTcpSocket>

#include <algorithm>
#include <memory>

namespace Flutterplay::Testing
{
namespace
{
QByteArray readResource(const QString &name)
{
    QFile file(name);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QByteArray reasonPhrase(int status)
{
    switch (status) {
    case 200:
        return "OK";
    case 206:
        return "Partial Content";
    case 400:
        return "Bad Request";
    case 401:
        return "Unauthorized";
    case 403:
        return "Forbidden";
    case 404:
        return "Not Found";
    case 416:
        return "Range Not Satisfiable";
    case 500:
        return "Internal Server Error";
    case 503:
        return "Service Unavailable";
    default:
        return "Status";
    }
}
} // namespace

MockHttpServer::MockHttpServer(bool useTls, QObject *parent)
    : QObject(parent)
    , m_useTls(useTls)
{
}

MockHttpServer::~MockHttpServer() = default;

bool MockHttpServer::start()
{
    if (!m_server) {
        if (m_useTls) {
            auto *server = new QSslServer(this);
            QSslConfiguration configuration = QSslConfiguration::defaultConfiguration();
            configuration.setLocalCertificate(QSslCertificate(readResource(QStringLiteral(":/flutterplay/testing/testcert.pem")), QSsl::Pem));
            configuration.setPrivateKey(QSslKey(readResource(QStringLiteral(":/flutterplay/testing/testkey.pem")), QSsl::Rsa, QSsl::Pem));
            server->setSslConfiguration(configuration);
            m_server = server;
        } else {
            m_server = new QTcpServer(this);
        }
        connect(m_server, &QTcpServer::pendingConnectionAvailable, this, &MockHttpServer::acceptConnection);
    }
    // A new start after stop() listens on the port of the first start, so the address of the server stays the same.
    if (!m_server->listen(QHostAddress::LocalHost, m_port)) {
        return false;
    }
    m_port = m_server->serverPort();
    return true;
}

void MockHttpServer::stop()
{
    if (m_server) {
        m_server->close();
    }
    // A server that is gone also ends the connections that are open. The HTTP client keeps spare connections that the server accepted
    // and that carry no request. Without this, a request after stop() could use such a connection and get an answer.
    const auto sockets = findChildren<QTcpSocket *>(Qt::FindDirectChildrenOnly);
    for (QTcpSocket *socket : sockets) {
        socket->abort();
    }
}

QUrl MockHttpServer::url() const
{
    QUrl url;
    url.setScheme(m_useTls ? QStringLiteral("https") : QStringLiteral("http"));
    url.setHost(QStringLiteral("127.0.0.1"));
    url.setPort(m_port);
    return url;
}

void MockHttpServer::setHandler(Handler handler)
{
    m_handler = std::move(handler);
}

void MockHttpServer::acceptConnection()
{
    while (QTcpSocket *socket = m_server->nextPendingConnection()) {
        socket->setParent(this);
        auto *buffer = new QByteArray;
        connect(socket, &QTcpSocket::readyRead, this, [this, socket, buffer]() {
            readFrom(socket, buffer);
        });
        connect(socket, &QTcpSocket::disconnected, socket, [socket, buffer]() {
            delete buffer;
            socket->deleteLater();
        });
        if (socket->bytesAvailable() > 0) {
            readFrom(socket, buffer);
        }
    }
}

bool MockHttpServer::parseRequest(const QByteArray &buffer, MockRequest *request)
{
    const qsizetype headerEnd = buffer.indexOf("\r\n\r\n");
    if (headerEnd < 0) {
        return false;
    }
    const QList<QByteArray> lines = buffer.left(headerEnd).split('\n');
    const QList<QByteArray> requestLine = lines.first().trimmed().split(' ');
    if (requestLine.size() < 2) {
        return false;
    }
    request->method = requestLine.at(0);
    const QUrl target = QUrl::fromEncoded(requestLine.at(1));
    request->path = target.path();
    request->query = QUrlQuery(target);
    for (qsizetype i = 1; i < lines.size(); ++i) {
        const qsizetype colon = lines.at(i).indexOf(':');
        if (colon > 0) {
            request->headers.insert(lines.at(i).left(colon).trimmed().toLower(), lines.at(i).mid(colon + 1).trimmed());
        }
    }
    const qsizetype bodyLength = request->headers.value("content-length", "0").toLongLong();
    const QByteArray body = buffer.mid(headerEnd + 4);
    if (body.size() < bodyLength) {
        return false;
    }
    request->body = body.left(bodyLength);
    return true;
}

void MockHttpServer::readFrom(QTcpSocket *socket, QByteArray *buffer)
{
    buffer->append(socket->readAll());
    if (!m_useTls && buffer->startsWith('\x16')) {
        // A TLS client hello. Many servers answer this with a plain HTTP error, and the client then sees no TLS record.
        socket->write("HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        socket->disconnectFromHost();
        return;
    }
    MockRequest request;
    if (!parseRequest(*buffer, &request)) {
        return;
    }
    buffer->clear();
    m_requests.append(request);

    MockResponse response;
    if (m_handler) {
        response = m_handler(request);
    } else {
        response.status = 404;
    }

    if (response.unsized) {
        if (response.delayMs > 0) {
            QTimer::singleShot(response.delayMs, socket, [socket = QPointer<QTcpSocket>(socket), response] {
                if (socket) {
                    sendUnsized(socket, response);
                }
            });
        } else {
            sendUnsized(socket, response);
        }
        return;
    }

    QByteArray reply = "HTTP/1.1 " + QByteArray::number(response.status) + ' ' + reasonPhrase(response.status) + "\r\n";
    reply += "Content-Type: " + response.contentType + "\r\n";
    reply += "Content-Length: " + QByteArray::number(response.body.size()) + "\r\n";
    reply += "Connection: close\r\n";
    for (const auto &header : std::as_const(response.headers)) {
        reply += header.first + ": " + header.second + "\r\n";
    }
    reply += "\r\n";
    const QByteArray body = response.cutBodyAfter >= 0 ? response.body.left(response.cutBodyAfter) : response.body;
    if (response.bytesPerSecond > 0) {
        const auto start = [reply, body, rate = response.bytesPerSecond, socket = QPointer<QTcpSocket>(socket)]() {
            if (socket) {
                sendSlowly(socket, reply, body, rate);
            }
        };
        if (response.delayMs > 0) {
            QTimer::singleShot(response.delayMs, socket, start);
        } else {
            start();
        }
        return;
    }
    reply += body;
    const auto send = [reply, socket = QPointer<QTcpSocket>(socket)]() {
        if (socket) {
            socket->write(reply);
            socket->disconnectFromHost();
        }
    };
    if (response.delayMs > 0) {
        QTimer::singleShot(response.delayMs, socket, send);
    } else {
        send();
    }
}

void MockHttpServer::sendSlowly(QTcpSocket *socket, const QByteArray &head, const QByteArray &body, int bytesPerSecond)
{
    socket->write(head);
    // A slice is the data of 50 ms. The timer belongs to the socket, so a closed connection ends it.
    constexpr int sliceMs = 50;
    const qsizetype sliceBytes = std::max<qsizetype>(1, static_cast<qsizetype>(bytesPerSecond) * sliceMs / 1000);
    auto sent = std::make_shared<qsizetype>(0);
    auto *timer = new QTimer(socket);
    timer->setTimerType(Qt::PreciseTimer);
    connect(timer, &QTimer::timeout, timer, [socket, timer, body, sliceBytes, sent]() {
        const QByteArray slice = body.mid(*sent, sliceBytes);
        *sent += slice.size();
        socket->write(slice);
        if (*sent >= body.size()) {
            timer->stop();
            socket->disconnectFromHost();
        }
    });
    timer->start(sliceMs);
}

void MockHttpServer::sendUnsized(QTcpSocket *socket, const MockResponse &response)
{
    QByteArray head = "HTTP/1.1 " + QByteArray::number(response.status) + ' ' + reasonPhrase(response.status) + "\r\n";
    head += "Content-Type: " + response.contentType + "\r\n";
    head += "Accept-Ranges: none\r\n";
    head += "Transfer-Encoding: chunked\r\n";
    head += "Connection: close\r\n";
    for (const auto &header : std::as_const(response.headers)) {
        head += header.first + ": " + header.second + "\r\n";
    }
    head += "\r\n";
    socket->write(head);

    // A slice is the data of 50 ms. The timer belongs to the socket, so a closed connection ends it.
    constexpr int sliceMs = 50;
    const qsizetype sliceBytes = response.bytesPerSecond > 0 ? std::max<qsizetype>(1, response.bytesPerSecond * sliceMs / 1000) : response.body.size();
    auto sent = std::make_shared<qsizetype>(0);
    auto *timer = new QTimer(socket);
    timer->setTimerType(Qt::PreciseTimer);
    const qsizetype limit = response.cutBodyAfter >= 0 ? std::min<qsizetype>(response.cutBodyAfter, response.body.size()) : response.body.size();
    const bool cut = limit < response.body.size();
    const auto step = [socket, timer, body = response.body.left(limit), cut, sliceBytes, sent]() {
        const QByteArray slice = body.mid(*sent, sliceBytes);
        *sent += slice.size();
        if (!slice.isEmpty()) {
            socket->write(QByteArray::number(slice.size(), 16) + "\r\n" + slice + "\r\n");
        }
        if (*sent >= body.size()) {
            timer->stop();
            if (!cut) {
                socket->write("0\r\n\r\n");
            }
            socket->disconnectFromHost();
        }
    };
    connect(timer, &QTimer::timeout, timer, step);
    if (response.bytesPerSecond > 0) {
        timer->start(sliceMs);
    }
    step();
}
} // namespace Flutterplay::Testing
