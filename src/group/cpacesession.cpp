// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/cpacesession.h"

#include "group/cpace.h"
#include "group/joinkey.h"

#include <sodium.h>

namespace Araeplay
{
namespace
{
unsigned char *bytes(QByteArray &data)
{
    return reinterpret_cast<unsigned char *>(data.data());
}

bool hasSize(const QByteArray &data, int size)
{
    return data.size() == size;
}
} // namespace

CpaceSession::CpaceSession(const Parameters &parameters)
    : m_role(parameters.role)
{
    const bool valid = JoinKey::isValid(parameters.joinKey) && hasSize(parameters.guestId, Cpace::idSize) && hasSize(parameters.hostId, Cpace::idSize)
        && hasSize(parameters.groupId, Cpace::idSize) && hasSize(parameters.sid, Cpace::sidSize);
    if (!valid) {
        fail(Error::InvalidParameters);
        return;
    }
    // sodium_init is safe to call more than once. It returns -1 only when the library cannot start.
    if (sodium_init() < 0) {
        fail(Error::CryptoFailure);
        return;
    }
    m_prs = parameters.joinKey.toLatin1();
    m_context = Cpace::lvCat({parameters.guestId, parameters.hostId, parameters.groupId, Cpace::protocolVersion});
    m_sid = parameters.sid;
}

CpaceSession::~CpaceSession()
{
    wipeSecrets();
}

QByteArray CpaceSession::createMessage()
{
    if (m_state != State::New) {
        fail(Error::WrongState);
        return {};
    }
    QByteArray scalar(Cpace::scalarSize, Qt::Uninitialized);
    crypto_core_ristretto255_scalar_random(bytes(scalar));
    const QByteArray message = createMessageWithScalar(scalar);
    Cpace::wipe(scalar);
    return message;
}

QByteArray CpaceSession::createMessageWithScalar(QByteArrayView scalar)
{
    if (m_state != State::New) {
        fail(Error::WrongState);
        return {};
    }
    QByteArray generator = Cpace::calculateGenerator(m_prs, m_context, m_sid);
    QByteArray message = generator.isEmpty() ? QByteArray() : Cpace::scalarMultVfy(scalar, generator);
    Cpace::wipe(generator);
    if (message.isEmpty()) {
        fail(Error::CryptoFailure);
        return {};
    }
    m_scalar = scalar.toByteArray();
    m_message = message;
    m_state = State::MessageCreated;
    return message;
}

bool CpaceSession::processPeerMessage(QByteArrayView peerMessage)
{
    if (m_state != State::MessageCreated) {
        return fail(Error::WrongState);
    }
    if (!Cpace::isAcceptablePoint(peerMessage)) {
        return fail(Error::InvalidPoint);
    }
    QByteArray k = Cpace::scalarMultVfy(m_scalar, peerMessage);
    if (k.isEmpty()) {
        return fail(Error::InvalidSecret);
    }

    const bool isGuest = m_role == GroupRole::Guest;
    const QByteArrayView ya = isGuest ? QByteArrayView(m_message) : peerMessage;
    const QByteArrayView yb = isGuest ? peerMessage : QByteArrayView(m_message);
    // The data ADa and ADb are empty. The IDs are in the context (DESIGN.md section 6.5).
    QByteArray isk = Cpace::intermediateSessionKey(m_sid, k, Cpace::transcriptIr(ya, {}, yb, {}));
    Cpace::wipe(k);
    Cpace::wipe(m_scalar);

    QByteArray macKey = Cpace::macKey(m_sid, isk);
    const QByteArray tagA = Cpace::confirmationTag(macKey, ya, {});
    const QByteArray tagB = Cpace::confirmationTag(macKey, yb, {});
    Cpace::wipe(macKey);
    m_localTag = isGuest ? tagA : tagB;
    m_expectedPeerTag = isGuest ? tagB : tagA;

    const bool derived = Cpace::deriveSessionKeys(m_sid, isk, m_keys);
    Cpace::wipe(isk);
    if (!derived) {
        return fail(Error::CryptoFailure);
    }
    m_state = State::KeysDerived;
    return true;
}

QByteArray CpaceSession::localConfirmation() const
{
    if (m_state == State::KeysDerived && m_role == GroupRole::Host) {
        return m_localTag;
    }
    if (isConfirmed() && m_role == GroupRole::Guest) {
        return m_localTag;
    }
    return {};
}

bool CpaceSession::verifyPeerConfirmation(QByteArrayView peerTag)
{
    if (m_state != State::KeysDerived) {
        return fail(Error::WrongState);
    }
    if (peerTag.size() != Cpace::tagSize || crypto_verify_64(bytes(m_expectedPeerTag), reinterpret_cast<const unsigned char *>(peerTag.constData())) != 0) {
        return fail(Error::ConfirmationFailed);
    }
    Cpace::wipe(m_expectedPeerTag);
    m_state = State::Confirmed;
    return true;
}

std::optional<SessionKeys> CpaceSession::takeSessionKeys()
{
    if (m_state != State::Confirmed) {
        return std::nullopt;
    }
    m_state = State::KeysTaken;
    return std::move(m_keys);
}

GroupRole CpaceSession::role() const
{
    return m_role;
}

bool CpaceSession::isConfirmed() const
{
    return m_state == State::Confirmed || m_state == State::KeysTaken;
}

bool CpaceSession::hasFailed() const
{
    return m_state == State::Failed;
}

CpaceSession::Error CpaceSession::error() const
{
    return m_error;
}

bool CpaceSession::fail(Error reason)
{
    wipeSecrets();
    // Keep the first error. A call in the failed state does not hide the cause.
    if (m_state != State::Failed) {
        m_state = State::Failed;
        m_error = reason;
    }
    return false;
}

void CpaceSession::wipeSecrets()
{
    Cpace::wipe(m_prs);
    Cpace::wipe(m_scalar);
    Cpace::wipe(m_localTag);
    Cpace::wipe(m_expectedPeerTag);
    m_keys.wipe();
}
} // namespace Araeplay
