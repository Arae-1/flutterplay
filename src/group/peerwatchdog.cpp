// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/peerwatchdog.h"

#include <QWebSocket>

namespace Araeplay
{
PeerWatchdog::PeerWatchdog(QWebSocket &socket, const Config &config, QObject *parent)
    : QObject(parent)
    , m_socket(socket)
    , m_config(config)
{
    m_timer.setInterval(m_config.pingIntervalMs);
    connect(&m_timer, &QTimer::timeout, this, &PeerWatchdog::tick);
    const auto heard = [this] { m_silence.restart(); };
    connect(&m_socket, &QWebSocket::pong, this, heard);
    connect(&m_socket, &QWebSocket::binaryMessageReceived, this, heard);
    connect(&m_socket, &QWebSocket::textMessageReceived, this, heard);
}

void PeerWatchdog::start()
{
    m_silence.restart();
    m_timer.start();
}

void PeerWatchdog::stop()
{
    m_timer.stop();
}

void PeerWatchdog::tick()
{
    if (m_silence.hasExpired(m_config.deadTimeoutMs)) {
        m_timer.stop();
        Q_EMIT timedOut();
        return;
    }
    m_socket.ping();
}
} // namespace Araeplay
