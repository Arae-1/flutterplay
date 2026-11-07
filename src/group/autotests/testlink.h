// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QHash>
#include <QHostAddress>
#include <QObject>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTimer>

namespace Araeplay::Testing
{
const QString linkLocalhost = QStringLiteral("127.0.0.1");

/// A TCP link between a guest and a host. It can delay the bytes, and it can drop all of them like a cut network does.
/// The two ends get no TCP close from it.
class TestLink : public QObject
{
public:
    explicit TestLink(quint16 hostPort, QObject *parent = nullptr)
        : QObject(parent)
        , m_hostPort(hostPort)
    {
        connect(&m_server, &QTcpServer::newConnection, this, [this] {
            auto *down = m_server.nextPendingConnection();
            auto *up = new QTcpSocket(this);
            down->setParent(this);
            connect(down, &QTcpSocket::readyRead, this, [this, down, up] { forward(down, up); });
            connect(up, &QTcpSocket::readyRead, this, [this, down, up] { forward(up, down); });
            connect(up, &QTcpSocket::connected, this, [down, up] {
                if (down->bytesAvailable() > 0) {
                    up->write(down->readAll());
                }
            });
            up->setSocketOption(QAbstractSocket::LowDelayOption, 1);
            down->setSocketOption(QAbstractSocket::LowDelayOption, 1);
            up->connectToHost(linkLocalhost, m_hostPort);
        });
        m_listening = m_server.listen(QHostAddress::LocalHost, 0);
    }

    bool isListening() const
    {
        return m_listening;
    }
    quint16 port() const
    {
        return m_server.serverPort();
    }
    /// Drop all bytes in both directions.
    void cut()
    {
        m_cut = true;
    }
    /// Let the bytes pass again. New connections work. A connection that was open before is not repaired.
    void restore()
    {
        m_cut = false;
    }
    /// Hold each chunk of bytes for this time before it goes on.
    void setDelayMs(int delayMs)
    {
        m_delayMs = delayMs;
    }

private:
    void forward(QTcpSocket *from, QTcpSocket *to)
    {
        const QByteArray bytes = from->readAll();
        if (m_cut || to->state() != QAbstractSocket::ConnectedState) {
            // Bytes that arrive before the upstream is connected stay in the buffer of the sender side. The first write flushes them.
            if (!m_cut && to->state() != QAbstractSocket::ConnectedState) {
                m_early[from].append(bytes);
            }
            return;
        }
        const QByteArray all = m_early.take(from) + bytes;
        if (m_delayMs == 0) {
            to->write(all);
            return;
        }
        QTimer::singleShot(m_delayMs, to, [to, all, this] {
            if (!m_cut && to->state() == QAbstractSocket::ConnectedState) {
                to->write(all);
            }
        });
    }

    QTcpServer m_server;
    quint16 m_hostPort;
    bool m_listening = false;
    bool m_cut = false;
    int m_delayMs = 0;
    QHash<QTcpSocket *, QByteArray> m_early;
};
} // namespace Araeplay::Testing
