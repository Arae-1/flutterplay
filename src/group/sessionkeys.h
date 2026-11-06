// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <sodium.h>

#include <array>

namespace Araeplay
{
/// The role of a device in the group handshake. The guest is the initiator. The host is the responder.
enum class GroupRole {
    Guest,
    Host,
};

/// The two keys of a connection, one for each direction (DESIGN.md section 6.5).
/// The object wipes the keys when it is destroyed. A copy is not possible.
class SessionKeys
{
public:
    static constexpr int keySize = 32;
    using Key = std::array<unsigned char, keySize>;

    SessionKeys() = default;
    SessionKeys(const SessionKeys &) = delete;
    SessionKeys &operator=(const SessionKeys &) = delete;
    SessionKeys(SessionKeys &&other) noexcept
        : guestToHost(other.guestToHost)
        , hostToGuest(other.hostToGuest)
    {
        other.wipe();
    }
    SessionKeys &operator=(SessionKeys &&other) noexcept
    {
        if (this != &other) {
            guestToHost = other.guestToHost;
            hostToGuest = other.hostToGuest;
            other.wipe();
        }
        return *this;
    }
    ~SessionKeys()
    {
        wipe();
    }

    void wipe()
    {
        sodium_memzero(guestToHost.data(), guestToHost.size());
        sodium_memzero(hostToGuest.data(), hostToGuest.size());
    }

    Key guestToHost{};
    Key hostToGuest{};
};
} // namespace Araeplay
