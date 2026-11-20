// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionkeys.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QtGlobal>

#include <memory>
#include <optional>

namespace Araeplay
{
struct AeadChannelTestAccess;

/// The encrypted frames of one connection (DESIGN.md section 6.6): XChaCha20-Poly1305 IETF.
/// The class is a wrapper of the channel of the Rust crate araeplay_group_crypto.
/// Each direction has its own key and its own message counter. The counter makes the nonce and is not sent.
/// The connection keeps the order of the frames. A lost, repeated, or reordered frame fails to decrypt.
/// After a failure the channel refuses all calls. The caller must close the connection.
class AeadChannel
{
public:
    /// The sender must close the connection before the counter reaches this value.
    static constexpr quint64 counterLimit = quint64(1) << 48;
    static constexpr int tagSize = 16;

    AeadChannel(GroupRole role, SessionKeys keys);
    ~AeadChannel();
    AeadChannel(const AeadChannel &) = delete;
    AeadChannel &operator=(const AeadChannel &) = delete;

    /// Encrypt one message. The result is `ciphertext || tag(16)`.
    /// Return no value when the channel has failed or the counter limit is reached.
    std::optional<QByteArray> seal(QByteArrayView plaintext);

    /// Decrypt one frame. Return no value when the frame is not valid. The channel then fails.
    std::optional<QByteArray> open(QByteArrayView frame);

    bool hasFailed() const;

private:
    friend struct AeadChannelTestAccess;

    void setSendCounterForTest(quint64 value);
    void setReceiveCounterForTest(quint64 value);

    struct Impl;
    std::unique_ptr<Impl> m_impl;
};
} // namespace Araeplay
