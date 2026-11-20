// SPDX-License-Identifier: GPL-3.0-or-later
//
// Golden vector generator for the Rust crate araeplay_group_crypto.
// It runs full handshakes of the C++ code (CpaceSession, AeadChannel) with FIXED inputs instead of random ones,
// and prints every message, key, and frame as hex. The Rust tests (src/tests/golden.rs) read the output
// (golden/handshake.txt) and must reproduce every line.
//
// Build and run (from the root of the repository; needs Qt6 Core, libsodium, CMake, Ninja):
//   cmake -S rust/crates/araeplay-group-crypto/golden -B build-golden -G Ninja
//   nice -n 10 ninja -C build-golden gen_golden
//   build-golden/gen_golden > rust/crates/araeplay-group-crypto/golden/handshake.txt
//
// The output has the format `key=value`, one per line, and the line `[case name]` before each case.
// A value that is not hex is plain text. `fail` and `ok` are results of one call.

#include "group/aeadchannel.h"
#include "group/cpace.h"
#include "group/cpacesession.h"

#include <QByteArray>
#include <QString>

#include <sodium.h>

#include <cstdio>
#include <optional>

namespace Araeplay
{
struct CpaceSessionTestAccess {
    static QByteArray createMessageWithScalar(CpaceSession &session, QByteArrayView scalar)
    {
        return session.createMessageWithScalar(scalar);
    }
};
} // namespace Araeplay

using namespace Araeplay;

namespace
{
void line(const char *key, const QByteArray &value)
{
    std::printf("%s=%s\n", key, value.toHex().constData());
}

void text(const char *key, const char *value)
{
    std::printf("%s=%s\n", key, value);
}

void result(const char *key, bool ok)
{
    text(key, ok ? "ok" : "fail");
}

/// A byte pattern: byte i is (seed + i * step) mod 256.
QByteArray pattern(int size, int seed, int step)
{
    QByteArray data;
    for (int i = 0; i < size; ++i) {
        data.append(static_cast<char>((seed + i * step) & 0xff));
    }
    return data;
}

SessionKeys copyOf(const SessionKeys &keys)
{
    SessionKeys copy;
    copy.guestToHost = keys.guestToHost;
    copy.hostToGuest = keys.hostToGuest;
    return copy;
}

QByteArray keyBytes(const SessionKeys::Key &key)
{
    return QByteArray(reinterpret_cast<const char *>(key.data()), static_cast<qsizetype>(key.size()));
}

struct CaseInput {
    const char *name;
    QString guestJoinKey;
    QString hostJoinKey;
    QByteArray guestId;
    QByteArray hostId;
    QByteArray groupId;
    QByteArray sid;
    QByteArray guestScalar;
    QByteArray hostScalar;
};

CpaceSession::Parameters parameters(const CaseInput &input, GroupRole role)
{
    CpaceSession::Parameters result;
    result.role = role;
    result.joinKey = role == GroupRole::Guest ? input.guestJoinKey : input.hostJoinKey;
    result.guestId = input.guestId;
    result.hostId = input.hostId;
    result.groupId = input.groupId;
    result.sid = input.sid;
    return result;
}

void runCase(const CaseInput &input)
{
    std::printf("[case %s]\n", input.name);
    text("guest_join_key", input.guestJoinKey.toLatin1().constData());
    text("host_join_key", input.hostJoinKey.toLatin1().constData());
    line("guest_id", input.guestId);
    line("host_id", input.hostId);
    line("group_id", input.groupId);
    line("sid", input.sid);
    line("guest_scalar", input.guestScalar);
    line("host_scalar", input.hostScalar);

    CpaceSession guest(parameters(input, GroupRole::Guest));
    CpaceSession host(parameters(input, GroupRole::Host));
    const QByteArray ya = CpaceSessionTestAccess::createMessageWithScalar(guest, input.guestScalar);
    const QByteArray yb = CpaceSessionTestAccess::createMessageWithScalar(host, input.hostScalar);
    line("ya", ya);
    line("yb", yb);

    // The generator of the guest and the intermediate values, from the building blocks. They use the join key of the guest.
    const QByteArray context = Cpace::lvCat({input.guestId, input.hostId, input.groupId, Cpace::protocolVersion});
    line("generator", Cpace::calculateGenerator(input.guestJoinKey.toLatin1(), context, input.sid));
    const QByteArray guestK = Cpace::scalarMultVfy(input.guestScalar, yb);
    line("guest_k", guestK);
    const QByteArray transcript = Cpace::transcriptIr(ya, {}, yb, {});
    line("transcript", transcript);
    const QByteArray guestIsk = Cpace::intermediateSessionKey(input.sid, guestK, transcript);
    line("guest_isk", guestIsk);
    line("guest_mac_key", Cpace::macKey(input.sid, guestIsk));

    result("host_process", host.processPeerMessage(ya));
    result("guest_process", guest.processPeerMessage(yb));
    const QByteArray hostTag = host.localConfirmation();
    line("host_tag", hostTag);
    const bool guestAccepts = guest.verifyPeerConfirmation(hostTag);
    result("guest_verify_host_tag", guestAccepts);
    text("guest_error", guestAccepts ? "none" : (guest.error() == CpaceSession::Error::ConfirmationFailed ? "confirmation_failed" : "other"));
    if (!guestAccepts) {
        line("guest_tag_after_failure", guest.localConfirmation());
        return;
    }
    const QByteArray guestTag = guest.localConfirmation();
    line("guest_tag", guestTag);
    result("host_verify_guest_tag", host.verifyPeerConfirmation(guestTag));

    const std::optional<SessionKeys> guestKeys = guest.takeSessionKeys();
    const std::optional<SessionKeys> hostKeys = host.takeSessionKeys();
    if (!guestKeys || !hostKeys) {
        text("keys", "missing");
        return;
    }
    line("key_guest_to_host", keyBytes(guestKeys->guestToHost));
    line("key_host_to_guest", keyBytes(guestKeys->hostToGuest));
    result("host_keys_equal", hostKeys->guestToHost == guestKeys->guestToHost && hostKeys->hostToGuest == guestKeys->hostToGuest);

    // The frames. The plaintexts are fixed. The counters start at 0.
    const QByteArray p0 = "hello host";
    const QByteArray p1;
    const QByteArray p2 = pattern(300, 7, 3);
    const QByteArray q0 = "hello guest";
    const QByteArray q1 = pattern(33, 200, 5);
    line("plain_g2h_0", p0);
    line("plain_g2h_1", p1);
    line("plain_g2h_2", p2);
    line("plain_h2g_0", q0);
    line("plain_h2g_1", q1);

    AeadChannel sender(GroupRole::Guest, copyOf(*guestKeys));
    AeadChannel receiver(GroupRole::Host, copyOf(*guestKeys));
    AeadChannel hostSender(GroupRole::Host, copyOf(*guestKeys));
    AeadChannel guestReceiver(GroupRole::Guest, copyOf(*guestKeys));
    const QByteArray f0 = *sender.seal(p0);
    const QByteArray f1 = *sender.seal(p1);
    const QByteArray f2 = *sender.seal(p2);
    const QByteArray g0 = *hostSender.seal(q0);
    const QByteArray g1 = *hostSender.seal(q1);
    line("frame_g2h_0", f0);
    line("frame_g2h_1", f1);
    line("frame_g2h_2", f2);
    line("frame_h2g_0", g0);
    line("frame_h2g_1", g1);
    // The receivers accept the frames in order.
    result("open_g2h_in_order", receiver.open(f0) == p0 && receiver.open(f1) == p1 && receiver.open(f2) == p2);
    result("open_h2g_in_order", guestReceiver.open(g0) == q0 && guestReceiver.open(g1) == q1);

    // A rejected frame: the frame with the counter 1 arrives first (a lost frame).
    {
        AeadChannel channel(GroupRole::Host, copyOf(*guestKeys));
        result("reject_wrong_counter", channel.open(f1).has_value());
        result("channel_failed_after_wrong_counter", channel.hasFailed());
        result("open_right_frame_after_failure", channel.open(f0).has_value());
    }
    // A rejected frame: one bit of the tag is changed.
    {
        AeadChannel channel(GroupRole::Host, copyOf(*guestKeys));
        QByteArray bad = f0;
        bad[bad.size() - 1] = static_cast<char>(bad[bad.size() - 1] ^ 1);
        line("frame_g2h_0_tampered", bad);
        result("reject_tampered_tag", channel.open(bad).has_value());
    }
    // A replayed counter: the same frame twice.
    {
        AeadChannel channel(GroupRole::Host, copyOf(*guestKeys));
        result("replay_first", channel.open(f0).has_value());
        result("replay_second", channel.open(f0).has_value());
    }
    // A reflected frame: the guest opens its own frame.
    {
        AeadChannel channel(GroupRole::Guest, copyOf(*guestKeys));
        result("reject_reflection", channel.open(f0).has_value());
    }
}
} // namespace

int main()
{
    if (sodium_init() < 0) {
        return 1;
    }
    // Case 1: the scalars of draft-irtf-cfrg-cpace-21 Appendix B.3, the sid of the draft, a mixed join key.
    runCase({"draft_scalars",
             QStringLiteral("aZ09bY"),
             QStringLiteral("aZ09bY"),
             pattern(16, 0x10, 1),
             pattern(16, 0x20, 1),
             pattern(16, 0x30, 1),
             QByteArray::fromHex("7e4b4791d6a8ef019b936c79fb7f2c57"),
             QByteArray::fromHex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08"),
             QByteArray::fromHex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d")});
    // Case 2: scalars with the top bit set (not reduced), other IDs, another join key.
    runCase({"high_scalars",
             QStringLiteral("0000zz"),
             QStringLiteral("0000zz"),
             pattern(16, 0xf0, 7),
             pattern(16, 0x81, 11),
             pattern(16, 0x05, 13),
             pattern(16, 0xaa, 3),
             pattern(32, 0xff, 255),
             pattern(32, 0x9c, 17)});
    // Case 3: the join keys differ, so the key confirmation must fail.
    runCase({"wrong_join_key",
             QStringLiteral("aZ09bY"),
             QStringLiteral("aZ09bX"),
             pattern(16, 0x10, 1),
             pattern(16, 0x20, 1),
             pattern(16, 0x30, 1),
             QByteArray::fromHex("7e4b4791d6a8ef019b936c79fb7f2c57"),
             QByteArray::fromHex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08"),
             QByteArray::fromHex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d")});
    return 0;
}
