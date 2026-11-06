// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/aeadchannel.h"

#include "group/cpace.h"

#include <QtEndian>

#include <sodium.h>

#include <array>
#include <utility>

namespace Araeplay
{
namespace
{
constexpr QByteArrayView guestToHostLabel = "guest-to-host";
constexpr QByteArrayView hostToGuestLabel = "host-to-guest";

const unsigned char *bytes(QByteArrayView data)
{
    return reinterpret_cast<const unsigned char *>(data.constData());
}

/// The nonce has 24 bytes: the counter as 64-bit little endian, then 16 zero bytes.
std::array<unsigned char, crypto_aead_xchacha20poly1305_ietf_NPUBBYTES> makeNonce(quint64 counter)
{
    std::array<unsigned char, crypto_aead_xchacha20poly1305_ietf_NPUBBYTES> nonce{};
    qToLittleEndian(counter, nonce.data());
    return nonce;
}

QByteArray associatedData(QByteArrayView directionLabel)
{
    return Cpace::lvCat({Cpace::protocolVersion, directionLabel});
}
} // namespace

AeadChannel::AeadChannel(GroupRole role, SessionKeys keys)
    : m_keys(std::move(keys))
    , m_role(role)
{
    const bool isGuest = role == GroupRole::Guest;
    m_sendAssociatedData = associatedData(isGuest ? guestToHostLabel : hostToGuestLabel);
    m_receiveAssociatedData = associatedData(isGuest ? hostToGuestLabel : guestToHostLabel);
    // sodium_init is safe to call more than once. It returns -1 only when the library cannot start.
    m_failed = sodium_init() < 0;
}

AeadChannel::~AeadChannel() = default;

std::optional<QByteArray> AeadChannel::seal(QByteArrayView plaintext)
{
    if (m_failed || m_sendCounter >= counterLimit) {
        fail();
        return std::nullopt;
    }
    const SessionKeys::Key &key = m_role == GroupRole::Guest ? m_keys.guestToHost : m_keys.hostToGuest;
    const auto nonce = makeNonce(m_sendCounter);
    QByteArray frame(plaintext.size() + tagSize, Qt::Uninitialized);
    unsigned long long frameSize = 0;
    crypto_aead_xchacha20poly1305_ietf_encrypt(reinterpret_cast<unsigned char *>(frame.data()),
                                               &frameSize,
                                               bytes(plaintext),
                                               static_cast<unsigned long long>(plaintext.size()),
                                               bytes(m_sendAssociatedData),
                                               static_cast<unsigned long long>(m_sendAssociatedData.size()),
                                               nullptr,
                                               nonce.data(),
                                               key.data());
    ++m_sendCounter;
    return frame;
}

std::optional<QByteArray> AeadChannel::open(QByteArrayView frame)
{
    if (m_failed || m_receiveCounter >= counterLimit || frame.size() < tagSize) {
        fail();
        return std::nullopt;
    }
    const SessionKeys::Key &key = m_role == GroupRole::Guest ? m_keys.hostToGuest : m_keys.guestToHost;
    const auto nonce = makeNonce(m_receiveCounter);
    QByteArray plaintext(frame.size() - tagSize, Qt::Uninitialized);
    unsigned long long plaintextSize = 0;
    const int status = crypto_aead_xchacha20poly1305_ietf_decrypt(reinterpret_cast<unsigned char *>(plaintext.data()),
                                                                  &plaintextSize,
                                                                  nullptr,
                                                                  bytes(frame),
                                                                  static_cast<unsigned long long>(frame.size()),
                                                                  bytes(m_receiveAssociatedData),
                                                                  static_cast<unsigned long long>(m_receiveAssociatedData.size()),
                                                                  nonce.data(),
                                                                  key.data());
    if (status != 0) {
        fail();
        return std::nullopt;
    }
    ++m_receiveCounter;
    return plaintext;
}

bool AeadChannel::hasFailed() const
{
    return m_failed;
}

void AeadChannel::fail()
{
    m_failed = true;
    m_keys.wipe();
}
} // namespace Araeplay
