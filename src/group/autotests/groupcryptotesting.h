// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Entry points of the crypto of the group module that only tests use. The product library does not have them.
// The code calls the test bridge araeplay_group_ffi_testing. Only test targets link this library.
#include "group/cpacesession.h"
#include "group/sessionkeys.h"

#include "araeplay_group_ffi_testing/src/testing.cxx.h"

#include <QByteArray>
#include <QByteArrayView>

#include <initializer_list>
#include <optional>

/// The building blocks of CPace (draft-irtf-cfrg-cpace-21, DESIGN.md section 6.5). They return the secrets as plain arrays.
namespace Araeplay::Cpace
{
/// Draft Appendix A.1.1: the LEB128 encoding of the length, followed by the data.
QByteArray prependLen(QByteArrayView data);

/// Draft Appendix A.1.3: the concatenation of prependLen() of all fields.
QByteArray lvCat(std::initializer_list<QByteArrayView> fields);

/// Draft Appendix A.2, with zero padding up to the first hash block.
QByteArray generatorString(QByteArrayView dsi, QByteArrayView prs, QByteArrayView ci, QByteArrayView sid, int sInBytes);

/// Draft Appendix A.3.4, the transcript of the initiator-responder setting.
QByteArray transcriptIr(QByteArrayView ya, QByteArrayView ada, QByteArrayView yb, QByteArrayView adb);

/// Draft section 8.3 with the group ristretto255 and SHA-512: the generator g of the password.
QByteArray calculateGenerator(QByteArrayView prs, QByteArrayView ci, QByteArrayView sid);

/// Draft section 8.3: scalar * point. Return an empty array when the point is not a valid encoding
/// or when the result is the identity element (scalar_mult_vfy of the draft).
QByteArray scalarMultVfy(QByteArrayView scalar, QByteArrayView point);

/// Return true when the bytes are a valid ristretto255 encoding of a point that is not the identity element.
bool isAcceptablePoint(QByteArrayView point);

/// Draft section 6.2.2 and Appendix B.3.5: ISK = H(lv_cat(DSI_ISK, sid, K) || transcript_ir(...)). The result has 64 bytes.
QByteArray intermediateSessionKey(QByteArrayView sid, QByteArrayView k, QByteArrayView transcript);

/// Draft section 10.4: mac_key = H(b"CPaceMac" || sid || ISK). The result has 64 bytes.
QByteArray macKey(QByteArrayView sid, QByteArrayView isk);

/// Draft section 10.4: HMAC-SHA512(mac_key, lv_cat(Y, AD)). The result has 64 bytes.
QByteArray confirmationTag(QByteArrayView macKey, QByteArrayView point, QByteArrayView ad);

/// DESIGN.md section 6.5: HKDF-SHA512 with salt sid, one 32-byte key for each direction.
/// Return false when the derivation fails.
bool deriveSessionKeys(QByteArrayView sid, QByteArrayView isk, SessionKeys &keys);
} // namespace Araeplay::Cpace

namespace Araeplay::Testing
{
/// A CPace session of the test bridge. It has the same calls as CpaceSession, and it can use a fixed scalar.
class CpaceSession
{
public:
    explicit CpaceSession(const Araeplay::CpaceSession::Parameters &parameters);

    /// Make the own message with the scalar of the caller. Return an empty array on failure.
    QByteArray createMessageWithScalar(QByteArrayView scalar);
    bool processPeerMessage(QByteArrayView peerMessage);
    QByteArray localConfirmation() const;
    bool verifyPeerConfirmation(QByteArrayView peerTag);
    std::optional<SessionKeys> takeSessionKeys();
    bool isConfirmed() const;
    bool hasFailed() const;

private:
    rust::Box<araeplay::group::testing::TestingSession> m_session;
};

/// A frame channel of the test bridge. It has the same calls as AeadChannel, and it can set the counters.
class AeadChannel
{
public:
    AeadChannel(GroupRole role, SessionKeys keys);

    std::optional<QByteArray> seal(QByteArrayView plaintext);
    std::optional<QByteArray> open(QByteArrayView frame);
    bool hasFailed() const;
    void setSendCounter(quint64 value);
    void setReceiveCounter(quint64 value);

private:
    rust::Box<araeplay::group::testing::TestingChannel> m_channel;
};
} // namespace Araeplay::Testing
