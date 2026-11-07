// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QTimer>

class QWebSocket;

namespace Araeplay
{
/// Finds a peer that has vanished (DESIGN.md section 6.4a).
///
/// A network that is cut, or a device that sleeps, gives no TCP close. The keepalive of TCP needs two hours by default. So the object
/// sends a WebSocket ping frame at each interval, and it counts every frame from the peer (a pong, or a message) as a sign of life.
/// The WebSocket layer of the peer answers a ping by itself, so the peer needs no code for this.
/// When the peer is silent for the dead time, the object emits timedOut() once and stops.
class PeerWatchdog : public QObject
{
    Q_OBJECT

public:
    struct Config {
        /// The time between two pings.
        int pingIntervalMs = 2000;
        /// The time without any frame from the peer after which the peer counts as gone.
        int deadTimeoutMs = 5000;
    };

    /// The socket must outlive the object.
    PeerWatchdog(QWebSocket &socket, const Config &config, QObject *parent = nullptr);

    /// Start to watch. The silence is counted from now.
    void start();
    void stop();

Q_SIGNALS:
    void timedOut();

private:
    void tick();

    QWebSocket &m_socket;
    Config m_config;
    QTimer m_timer;
    QElapsedTimer m_silence;
};
} // namespace Araeplay
