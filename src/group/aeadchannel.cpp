// SPDX-License-Identifier: GPL-3.0-or-later
// The frame channel is in the Rust crate araeplay_group_crypto. This file converts the types and calls the crate.
#include "group/aeadchannel.h"

#include "group/rustbytes.h"

namespace Araeplay
{
struct AeadChannel::Impl {
    rust::Box<araeplay::group::ChannelHandle> channel;
};

AeadChannel::AeadChannel(GroupRole role, SessionKeys keys)
    : m_impl(new Impl{araeplay::group::aead_channel_new(role == GroupRole::Host, rust::Slice<const std::uint8_t>(keys.guestToHost.data(), keys.guestToHost.size()),
                                                        rust::Slice<const std::uint8_t>(keys.hostToGuest.data(), keys.hostToGuest.size()))})
{
    // The Rust channel owns a copy of the keys. The parameter wipes its own keys when it is destroyed.
    keys.wipe();
}

AeadChannel::~AeadChannel() = default;

std::optional<QByteArray> AeadChannel::seal(QByteArrayView plaintext)
{
    const araeplay::group::Frame frame = araeplay::group::aead_seal(*m_impl->channel, RustBytes::view(plaintext));
    if (!frame.ok) {
        return std::nullopt;
    }
    return RustBytes::toArray(frame.data);
}

std::optional<QByteArray> AeadChannel::open(QByteArrayView frame)
{
    const araeplay::group::Frame result = araeplay::group::aead_open(*m_impl->channel, RustBytes::view(frame));
    if (!result.ok) {
        return std::nullopt;
    }
    return RustBytes::toArray(result.data);
}

bool AeadChannel::hasFailed() const
{
    return araeplay::group::aead_has_failed(*m_impl->channel);
}

void AeadChannel::setSendCounterForTest(quint64 value)
{
    araeplay::group::aead_set_send_counter(*m_impl->channel, value);
}

void AeadChannel::setReceiveCounterForTest(quint64 value)
{
    araeplay::group::aead_set_receive_counter(*m_impl->channel, value);
}
} // namespace Araeplay
