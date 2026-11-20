// SPDX-License-Identifier: GPL-3.0-or-later
// The handshake is in the Rust crate araeplay_group_crypto. This file converts the types and calls the crate.
#include "group/cpacesession.h"

#include "group/cpace.h"
#include "group/rustbytes.h"

namespace Araeplay
{
namespace
{
using araeplay::group::CpaceError;
using RustBytes::view;

CpaceSession::Error toError(CpaceError error)
{
    switch (error) {
    case CpaceError::None:
        return CpaceSession::Error::None;
    case CpaceError::InvalidParameters:
        return CpaceSession::Error::InvalidParameters;
    case CpaceError::WrongState:
        return CpaceSession::Error::WrongState;
    case CpaceError::InvalidPoint:
        return CpaceSession::Error::InvalidPoint;
    case CpaceError::InvalidSecret:
        return CpaceSession::Error::InvalidSecret;
    case CpaceError::ConfirmationFailed:
        return CpaceSession::Error::ConfirmationFailed;
    case CpaceError::CryptoFailure:
        break;
    }
    return CpaceSession::Error::CryptoFailure;
}
} // namespace

struct CpaceSession::Impl {
    rust::Box<araeplay::group::CpaceHandle> session;
};

CpaceSession::CpaceSession(const Parameters &parameters)
    : m_role(parameters.role)
{
    // The join key is the password. The copy in UTF-8 is wiped after the call. The crate wipes its own copy.
    QByteArray joinKey = parameters.joinKey.toUtf8();
    m_impl.reset(new Impl{araeplay::group::cpace_session_new(parameters.role == GroupRole::Host,
                                                             rust::Str(joinKey.constData(), static_cast<std::size_t>(joinKey.size())),
                                                             view(parameters.guestId),
                                                             view(parameters.hostId),
                                                             view(parameters.groupId),
                                                             view(parameters.sid))});
    Cpace::wipe(joinKey);
}

CpaceSession::~CpaceSession() = default;

QByteArray CpaceSession::createMessage()
{
    QByteArray message(Cpace::pointSize, Qt::Uninitialized);
    if (araeplay::group::cpace_create_message(*m_impl->session, RustBytes::writable(message)) != CpaceError::None) {
        return {};
    }
    return message;
}

QByteArray CpaceSession::createMessageWithScalar(QByteArrayView scalar)
{
    QByteArray message(Cpace::pointSize, Qt::Uninitialized);
    if (araeplay::group::cpace_create_message_with_scalar(*m_impl->session, view(scalar), RustBytes::writable(message)) != CpaceError::None) {
        return {};
    }
    return message;
}

bool CpaceSession::processPeerMessage(QByteArrayView peerMessage)
{
    return araeplay::group::cpace_process_peer_message(*m_impl->session, view(peerMessage)) == CpaceError::None;
}

QByteArray CpaceSession::localConfirmation() const
{
    QByteArray tag(Cpace::tagSize, Qt::Uninitialized);
    if (!araeplay::group::cpace_local_confirmation(*m_impl->session, RustBytes::writable(tag))) {
        return {};
    }
    return tag;
}

bool CpaceSession::verifyPeerConfirmation(QByteArrayView peerTag)
{
    return araeplay::group::cpace_verify_peer_confirmation(*m_impl->session, view(peerTag)) == CpaceError::None;
}

std::optional<SessionKeys> CpaceSession::takeSessionKeys()
{
    SessionKeys keys;
    if (!araeplay::group::cpace_take_session_keys(*m_impl->session, RustBytes::writable(keys.guestToHost), RustBytes::writable(keys.hostToGuest))) {
        return std::nullopt;
    }
    return keys;
}

GroupRole CpaceSession::role() const
{
    return m_role;
}

bool CpaceSession::isConfirmed() const
{
    return araeplay::group::cpace_is_confirmed(*m_impl->session);
}

bool CpaceSession::hasFailed() const
{
    return araeplay::group::cpace_has_failed(*m_impl->session);
}

CpaceSession::Error CpaceSession::error() const
{
    return toError(araeplay::group::cpace_error(*m_impl->session));
}
} // namespace Araeplay
