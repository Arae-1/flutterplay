// SPDX-License-Identifier: GPL-3.0-or-later
#include "groupcryptotesting.h"

#include "group/cpace.h"

namespace
{
namespace bridge = araeplay::group::testing;

rust::Slice<const std::uint8_t> view(QByteArrayView data)
{
    return rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t *>(data.constData()), static_cast<std::size_t>(data.size()));
}

rust::Slice<std::uint8_t> writable(QByteArray &data)
{
    return rust::Slice<std::uint8_t>(reinterpret_cast<std::uint8_t *>(data.data()), static_cast<std::size_t>(data.size()));
}

template<std::size_t N>
rust::Slice<std::uint8_t> writable(std::array<unsigned char, N> &data)
{
    return rust::Slice<std::uint8_t>(data.data(), N);
}

QByteArray toArray(const rust::Vec<std::uint8_t> &data)
{
    return QByteArray(reinterpret_cast<const char *>(data.data()), static_cast<qsizetype>(data.size()));
}
} // namespace

namespace Araeplay::Cpace
{
QByteArray prependLen(QByteArrayView data)
{
    return toArray(bridge::testing_prepend_len(view(data)));
}

QByteArray lvCat(std::initializer_list<QByteArrayView> fields)
{
    QByteArray result;
    for (const QByteArrayView field : fields) {
        result.append(prependLen(field));
    }
    return result;
}

QByteArray generatorString(QByteArrayView dsi, QByteArrayView prs, QByteArrayView ci, QByteArrayView sid, int sInBytes)
{
    return toArray(bridge::testing_generator_string(view(dsi), view(prs), view(ci), view(sid), static_cast<std::size_t>(sInBytes)));
}

QByteArray transcriptIr(QByteArrayView ya, QByteArrayView ada, QByteArrayView yb, QByteArrayView adb)
{
    return toArray(bridge::testing_transcript_ir(view(ya), view(ada), view(yb), view(adb)));
}

QByteArray calculateGenerator(QByteArrayView prs, QByteArrayView ci, QByteArrayView sid)
{
    return toArray(bridge::testing_calculate_generator(view(prs), view(ci), view(sid)));
}

QByteArray scalarMultVfy(QByteArrayView scalar, QByteArrayView point)
{
    return toArray(bridge::testing_scalar_mult_vfy(view(scalar), view(point)));
}

bool isAcceptablePoint(QByteArrayView point)
{
    return bridge::testing_is_acceptable_point(view(point));
}

QByteArray intermediateSessionKey(QByteArrayView sid, QByteArrayView k, QByteArrayView transcript)
{
    return toArray(bridge::testing_intermediate_session_key(view(sid), view(k), view(transcript)));
}

QByteArray macKey(QByteArrayView sid, QByteArrayView isk)
{
    return toArray(bridge::testing_mac_key(view(sid), view(isk)));
}

QByteArray confirmationTag(QByteArrayView macKey, QByteArrayView point, QByteArrayView ad)
{
    return toArray(bridge::testing_confirmation_tag(view(macKey), view(point), view(ad)));
}

bool deriveSessionKeys(QByteArrayView sid, QByteArrayView isk, SessionKeys &keys)
{
    return bridge::testing_derive_session_keys(view(sid), view(isk), writable(keys.guestToHost), writable(keys.hostToGuest));
}
} // namespace Araeplay::Cpace

namespace Araeplay::Testing
{
CpaceSession::CpaceSession(const Araeplay::CpaceSession::Parameters &parameters)
    : m_session(bridge::testing_session_new(parameters.role == GroupRole::Host, rust::Str(parameters.joinKey.toUtf8().constData()), view(parameters.guestId),
                                            view(parameters.hostId), view(parameters.groupId), view(parameters.sid)))
{
}

QByteArray CpaceSession::createMessageWithScalar(QByteArrayView scalar)
{
    QByteArray message(Cpace::pointSize, Qt::Uninitialized);
    if (!bridge::testing_session_create_message_with_scalar(*m_session, view(scalar), writable(message))) {
        return {};
    }
    return message;
}

bool CpaceSession::processPeerMessage(QByteArrayView peerMessage)
{
    return bridge::testing_session_process_peer_message(*m_session, view(peerMessage));
}

QByteArray CpaceSession::localConfirmation() const
{
    QByteArray tag(Cpace::tagSize, Qt::Uninitialized);
    if (!bridge::testing_session_local_confirmation(*m_session, writable(tag))) {
        return {};
    }
    return tag;
}

bool CpaceSession::verifyPeerConfirmation(QByteArrayView peerTag)
{
    return bridge::testing_session_verify_peer_confirmation(*m_session, view(peerTag));
}

std::optional<SessionKeys> CpaceSession::takeSessionKeys()
{
    SessionKeys keys;
    if (!bridge::testing_session_take_session_keys(*m_session, writable(keys.guestToHost), writable(keys.hostToGuest))) {
        return std::nullopt;
    }
    return keys;
}

bool CpaceSession::isConfirmed() const
{
    return bridge::testing_session_is_confirmed(*m_session);
}

bool CpaceSession::hasFailed() const
{
    return bridge::testing_session_has_failed(*m_session);
}

AeadChannel::AeadChannel(GroupRole role, SessionKeys keys)
    : m_channel(bridge::testing_channel_new(role == GroupRole::Host, rust::Slice<const std::uint8_t>(keys.guestToHost.data(), keys.guestToHost.size()),
                                            rust::Slice<const std::uint8_t>(keys.hostToGuest.data(), keys.hostToGuest.size())))
{
    keys.wipe();
}

std::optional<QByteArray> AeadChannel::seal(QByteArrayView plaintext)
{
    const bridge::TestingFrame frame = bridge::testing_aead_seal(*m_channel, view(plaintext));
    if (!frame.ok) {
        return std::nullopt;
    }
    return toArray(frame.data);
}

std::optional<QByteArray> AeadChannel::open(QByteArrayView frame)
{
    const bridge::TestingFrame result = bridge::testing_aead_open(*m_channel, view(frame));
    if (!result.ok) {
        return std::nullopt;
    }
    return toArray(result.data);
}

bool AeadChannel::hasFailed() const
{
    return bridge::testing_aead_has_failed(*m_channel);
}

void AeadChannel::setSendCounter(quint64 value)
{
    bridge::testing_aead_set_send_counter(*m_channel, value);
}

void AeadChannel::setReceiveCounter(quint64 value)
{
    bridge::testing_aead_set_receive_counter(*m_channel, value);
}
} // namespace Araeplay::Testing
