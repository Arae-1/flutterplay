// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>
#include <QtGlobal>

namespace Araeplay
{
/// Clock sync request from a member. @c t1 is the time on the clock of the member at the send.
struct PingMessage {
    qint64 t1 = 0;
};

/// Clock sync answer from the host. @c t2 and @c t3 are times on the clock of the host.
struct PongMessage {
    qint64 t1 = 0; ///< copied from the ping
    qint64 t2 = 0; ///< when the host received the ping
    qint64 t3 = 0; ///< when the host sent this answer
};

/// The state of the playback on the host.
/// At the host time @c hostTimeNs the audio position was @c positionNs.
/// When @c playing is true, the position moves with the rate @c speed from that time.
/// For a track that starts later, @c hostTimeNs is in the future and @c positionNs is 0.
struct StateMessage {
    quint64 seq = 0;
    QString trackId;
    qint64 positionNs = 0;
    qint64 hostTimeNs = 0;
    bool playing = false;
    double speed = 1.0;
};
} // namespace Araeplay
