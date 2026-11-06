// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionkeys.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QString>

#include <optional>

namespace Araeplay
{
struct CpaceSessionTestAccess;

/// One run of the CPace handshake for one device (DESIGN.md section 6.5).
/// The guest is the initiator and the host is the responder. The class does no input or output.
/// The caller sends the messages. The order of the calls is:
///
/// - Guest: createMessage(), send it. processPeerMessage(Yb). verifyPeerConfirmation(Tb). Then localConfirmation(), send it.
/// - Host: createMessage(). processPeerMessage(Ya). Send the own message and localConfirmation(). verifyPeerConfirmation(Ta).
///
/// After a successful verifyPeerConfirmation() the caller takes the keys with takeSessionKeys().
/// A failed step puts the session in a failed state and wipes all secrets. A session runs one handshake only.
class CpaceSession
{
public:
    struct Parameters {
        GroupRole role = GroupRole::Guest;
        /// The join key, 6 characters (see JoinKey). It is the password of the exchange.
        QString joinKey;
        /// Random 16-byte IDs of the two devices and of the group.
        QByteArray guestId;
        QByteArray hostId;
        QByteArray groupId;
        /// Random 16-byte value of the attempt. The host makes it and sends it in the message `hello`.
        QByteArray sid;
    };

    enum class Error {
        None,
        InvalidParameters,
        WrongState,
        /// The message of the peer is not a valid point, or it is the identity element.
        InvalidPoint,
        /// The result of the key exchange is the identity element.
        InvalidSecret,
        /// The tag of the peer is wrong. For a host this counts as a failed attempt.
        ConfirmationFailed,
        /// A function of libsodium failed.
        CryptoFailure,
    };

    explicit CpaceSession(const Parameters &parameters);
    ~CpaceSession();
    CpaceSession(const CpaceSession &) = delete;
    CpaceSession &operator=(const CpaceSession &) = delete;

    /// Make the own message (the point Ya for a guest, Yb for a host). Return an empty array on failure.
    QByteArray createMessage();

    /// Check the message of the peer and compute the keys. Return false on failure.
    bool processPeerMessage(QByteArrayView peerMessage);

    /// The own key confirmation tag (Ta for a guest, Tb for a host). Return an empty array when the call is not allowed yet.
    /// A guest gets the tag only after the tag of the host is correct.
    QByteArray localConfirmation() const;

    /// Check the tag of the peer in constant time. Return false when the tag is wrong.
    bool verifyPeerConfirmation(QByteArrayView peerTag);

    /// Return the keys one time, after both tags are correct. After that the session holds no keys.
    std::optional<SessionKeys> takeSessionKeys();

    GroupRole role() const;
    bool isConfirmed() const;
    bool hasFailed() const;
    Error error() const;

private:
    friend struct CpaceSessionTestAccess;

    enum class State {
        New,
        MessageCreated,
        KeysDerived,
        Confirmed,
        KeysTaken,
        Failed,
    };

    QByteArray createMessageWithScalar(QByteArrayView scalar);
    bool fail(Error reason);
    void wipeSecrets();

    GroupRole m_role;
    State m_state = State::New;
    Error m_error = Error::None;
    QByteArray m_prs;
    QByteArray m_context;
    QByteArray m_sid;
    QByteArray m_scalar;
    QByteArray m_message;
    QByteArray m_localTag;
    QByteArray m_expectedPeerTag;
    SessionKeys m_keys;
};
} // namespace Araeplay
