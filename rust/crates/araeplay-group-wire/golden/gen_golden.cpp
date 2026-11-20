// SPDX-License-Identifier: GPL-3.0-or-later
// Reference bytes of the group wire layer of the C++ code (src/group, protocol araeplay/4).
//
// Source of golden.txt and of the check: the C++ code of commit 1c40c19 and Qt 6.11.2. The generator
// compiles the files of src/group by path. The C++ wire code goes away when the Rust crate replaces it
// (and M4 changes the transport and CPace files that are linked). To make the file again, check out
// that commit in another directory (git worktree add DIR 1c40c19) and build the generator there.
//
// Build, from the root of the repository (needs Qt 6 Core, Network, WebSockets, and libsodium; no Rust):
//   cmake -S rust/crates/araeplay-group-wire/golden -B build-golden -G Ninja -DCMAKE_BUILD_TYPE=Debug
//   nice -n 10 ninja -C build-golden gen_golden
//
// Modes:
//   build-golden/gen_golden > rust/crates/araeplay-group-wire/golden/golden.txt
//       Write the golden file. For each kind of message, the file has instances (the C++ code encoded them),
//       cuts and changes of these bytes, and random bytes. A line has the verdict of the C++ decoder.
//   build-golden/gen_golden --tables > rust/crates/araeplay-group-wire/src/unicode_tables.rs
//       Write the tables of the sanitizer of the group name (categories and white space of Qt).
//   build-golden/gen_golden --check FILE
//       Read a file that the Rust code wrote (cargo run --example write_cross), decode each line with the
//       C++ code, and compare. The exit code is 1 when a line differs.
//
// Format of a line (fields are separated by one space; "-" is no bytes):
//   ok      KIND HEX DUMP          The C++ decoder reads HEX. DUMP shows the fields. The encoder gives HEX again.
//   lenient KIND HEX HEX2 DUMP     As ok, but the C++ encoder gives HEX2 (a flag byte that is not 0 or 1).
//   fail    KIND HEX MESSAGE       The C++ decoder rejects HEX. MESSAGE is the log text (empty when the kind does not log).
// The tokens of a DUMP: a number in decimal; s~ for a null QString; s: and the UTF-16 units as 4 hex digits
// each for a QString; b~ or b: and hex for a QByteArray; d: and 16 hex digits (the bits) for a double.
#include "group/discoveryrecord.h"
#include "group/groupwire.h"
#include "group/sessionmessages.h"
#include "group/synctransportlink.h"

#include <QByteArray>
#include <QCoreApplication>
#include <QFile>
#include <QSet>
#include <QString>
#include <QStringList>

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <functional>
#include <limits>
#include <map>
#include <optional>

using namespace Araeplay;

namespace
{
// ---------------------------------------------------------------------------------------------------------
// Log capture: the decoders of the session messages write the reason to the category araeplay.group.
QString g_lastLog;

void captureHandler(QtMsgType type, const QMessageLogContext &context, const QString &message)
{
    if (type == QtWarningMsg && context.category && QLatin1String(context.category) == QLatin1String("araeplay.group")) {
        g_lastLog = message;
    }
}

// ---------------------------------------------------------------------------------------------------------
// The same linear congruential generator as in tests/common/mod.rs.
struct Lcg {
    uint32_t state;
    explicit Lcg(uint32_t seed)
        : state(seed * 2654435761U + 12345U)
    {
    }
    uint32_t next()
    {
        state = state * 1664525U + 1013904223U;
        return state >> 8;
    }
    uint32_t below(uint32_t limit)
    {
        return next() % limit;
    }
};

// ---------------------------------------------------------------------------------------------------------
// The dump of fields.
class Tok
{
public:
    Tok &u(quint64 value)
    {
        m_parts << QString::number(value);
        return *this;
    }
    Tok &i(qint64 value)
    {
        m_parts << QString::number(value);
        return *this;
    }
    Tok &f(bool value)
    {
        m_parts << QString(value ? QLatin1Char('1') : QLatin1Char('0'));
        return *this;
    }
    Tok &s(const QString &value)
    {
        if (value.isNull()) {
            m_parts << QStringLiteral("s~");
            return *this;
        }
        QString text = QStringLiteral("s:");
        for (const QChar unit : value) {
            text += QStringLiteral("%1").arg(uint(unit.unicode()), 4, 16, QLatin1Char('0'));
        }
        m_parts << text;
        return *this;
    }
    Tok &b(const QByteArray &value)
    {
        m_parts << (value.isNull() ? QStringLiteral("b~") : QStringLiteral("b:") + QString::fromLatin1(value.toHex()));
        return *this;
    }
    Tok &d(double value)
    {
        quint64 bits = 0;
        std::memcpy(&bits, &value, sizeof bits);
        m_parts << QStringLiteral("d:%1").arg(bits, 16, 16, QLatin1Char('0'));
        return *this;
    }
    QString str() const
    {
        return m_parts.join(QLatin1Char(' '));
    }

private:
    QStringList m_parts;
};

void dumpSong(Tok &t, const SongInfo &v)
{
    t.s(v.songId).s(v.title).s(v.artist).s(v.album).i(v.durationMs);
}
void dumpItem(Tok &t, const QueueItem &v)
{
    t.u(v.itemId);
    dumpSong(t, v.song);
    t.s(v.addedBy);
}
void dumpSuggestion(Tok &t, const Suggestion &v)
{
    t.u(v.suggestionId).u(v.memberId).s(v.memberName);
    dumpSong(t, v.song);
}
void dumpMember(Tok &t, const MemberInfo &v)
{
    t.u(v.memberId).s(v.name);
}
void dumpState(Tok &t, const GroupState &v)
{
    t.s(v.groupName).u(quint8(v.mode)).u(v.version).u(v.queue.size());
    for (const QueueItem &item : v.queue) {
        dumpItem(t, item);
    }
    t.u(v.currentItemId).f(v.playing).i(v.positionNs).f(v.shuffle).u(quint8(v.repeat)).u(v.upcomingItemId).f(v.advanced);
    t.u(v.members.size());
    for (const MemberInfo &member : v.members) {
        dumpMember(t, member);
    }
    t.u(v.suggestions.size());
    for (const Suggestion &suggestion : v.suggestions) {
        dumpSuggestion(t, suggestion);
    }
}

// ---------------------------------------------------------------------------------------------------------
// A kind of message: the decoder, with a dump of the fields, and the encoder for the check of the bytes.
struct Verdict {
    bool ok = false;
    QString dump; ///< the fields, when ok
    QByteArray canonical; ///< what the encoder gives for the fields, when ok
    QString message; ///< the log text, when not ok
};

using Decoder = std::function<Verdict(const QByteArray &)>;

template<typename Message>
Decoder makeDecoder(std::optional<Message> (*decode)(QByteArrayView), QByteArray (*encode)(const Message &), void (*dump)(Tok &, const Message &))
{
    return [=](const QByteArray &bytes) {
        Verdict verdict;
        g_lastLog.clear();
        const std::optional<Message> message = decode(bytes);
        if (!message) {
            verdict.message = g_lastLog;
            const QString prefix = QStringLiteral(" cannot be read: ");
            if (const qsizetype at = verdict.message.indexOf(prefix); at >= 0) {
                verdict.message = verdict.message.mid(at + prefix.size());
            }
            return verdict;
        }
        Tok t;
        dump(t, *message);
        verdict.ok = true;
        verdict.dump = t.str();
        verdict.canonical = encode(*message);
        return verdict;
    };
}

QString unitsToText(const QByteArray &bytes)
{
    QString text;
    for (qsizetype i = 0; i + 1 < bytes.size(); i += 2) {
        text.append(QChar(quint16((quint8(bytes[i]) << 8) | quint8(bytes[i + 1]))));
    }
    return text;
}

QByteArray textToUnits(const QString &text)
{
    QByteArray bytes;
    for (const QChar unit : text) {
        bytes.append(char(unit.unicode() >> 8));
        bytes.append(char(unit.unicode() & 0xFF));
    }
    return bytes;
}

std::map<QString, Decoder> makeKinds()
{
    std::map<QString, Decoder> kinds;
    auto add = [&](const char *name, Decoder decoder) { kinds.emplace(QString::fromLatin1(name), std::move(decoder)); };

    add("join", makeDecoder<GroupWire::Join>(
                    GroupWire::decodeJoin, GroupWire::encodeJoin, [](Tok &t, const GroupWire::Join &v) { t.b(v.version).b(v.guestId); }));
    add("hello_frame", makeDecoder<GroupWire::Hello>(
                           GroupWire::decodeHello, GroupWire::encodeHello,
                           [](Tok &t, const GroupWire::Hello &v) { t.b(v.version).b(v.hostId).b(v.groupId).b(v.sid); }));
    add("handshake", makeDecoder<GroupWire::HandshakeFrame>(
                         GroupWire::decodeHandshake,
                         [](const GroupWire::HandshakeFrame &v) { return GroupWire::encodeHandshake(v.type, v.body); },
                         [](Tok &t, const GroupWire::HandshakeFrame &v) { t.u(quint8(v.type)).b(v.body); }));
    // The transports split the plaintext of the encrypted channel: the first byte is the type. An empty plaintext closes the connection.
    add("plaintext", [](const QByteArray &bytes) {
        Verdict verdict;
        if (bytes.isEmpty()) {
            return verdict;
        }
        Tok t;
        t.u(quint8(bytes.at(0))).b(bytes.mid(1));
        verdict.ok = true;
        verdict.dump = t.str();
        verdict.canonical = bytes;
        return verdict;
    });

    using namespace SessionWire;
    add("hello", makeDecoder<SessionMessages::Hello>(
                     decodeHello, [](const SessionMessages::Hello &v) { return encode(v); },
                     [](Tok &t, const SessionMessages::Hello &v) { t.s(v.name); }));
    add("command", makeDecoder<CommandMessage>(
                       decodeCommand, [](const CommandMessage &v) { return encode(v); }, [](Tok &t, const CommandMessage &v) {
                           const Command &c = v.command;
                           t.u(v.requestId).u(quint8(c.kind)).u(c.id).u(c.targetId).u(quint8(c.placement)).i(c.positionNs).f(c.flag);
                           t.u(quint8(c.repeat)).u(quint8(c.mode));
                           dumpSong(t, c.song);
                           t.f(c.stateSeen).u(c.seenItemId).f(c.seenPlaying);
                       }));
    add("snapshot", makeDecoder<Snapshot>(
                        decodeSnapshot, [](const Snapshot &v) { return encode(v); }, [](Tok &t, const Snapshot &v) {
                            dumpState(t, v.state);
                            t.u(v.selfId).s(v.selfName);
                        }));
    add("queue_insert", makeDecoder<QueueInsert>(
                            decodeQueueInsert, [](const QueueInsert &v) { return encode(v); }, [](Tok &t, const QueueInsert &v) {
                                t.u(v.version).u(v.afterItemId);
                                dumpItem(t, v.item);
                            }));
    add("queue_remove", makeDecoder<QueueRemove>(
                            decodeQueueRemove, [](const QueueRemove &v) { return encode(v); },
                            [](Tok &t, const QueueRemove &v) { t.u(v.version).u(v.itemId); }));
    add("queue_move", makeDecoder<QueueMove>(
                          decodeQueueMove, [](const QueueMove &v) { return encode(v); },
                          [](Tok &t, const QueueMove &v) { t.u(v.version).u(v.itemId).u(v.afterItemId); }));
    add("queue_clear", makeDecoder<QueueClear>(
                           decodeQueueClear, [](const QueueClear &v) { return encode(v); }, [](Tok &t, const QueueClear &v) { t.u(v.version); }));
    add("playback", makeDecoder<SessionMessages::Playback>(
                        decodePlayback, [](const SessionMessages::Playback &v) { return encode(v); },
                        [](Tok &t, const SessionMessages::Playback &v) {
                            t.u(v.version).u(v.currentItemId).f(v.playing).i(v.positionNs).f(v.shuffle).u(quint8(v.repeat)).u(v.upcomingItemId).f(v.advanced);
                        }));
    add("mode_changed", makeDecoder<ModeChanged>(
                            decodeModeChanged, [](const ModeChanged &v) { return encode(v); },
                            [](Tok &t, const ModeChanged &v) { t.u(v.version).u(quint8(v.mode)); }));
    add("members", makeDecoder<Members>(
                       decodeMembers, [](const Members &v) { return encode(v); }, [](Tok &t, const Members &v) {
                           t.u(v.version).u(v.members.size());
                           for (const MemberInfo &member : v.members) {
                               dumpMember(t, member);
                           }
                       }));
    add("suggestion_added", makeDecoder<SuggestionAdded>(
                                decodeSuggestionAdded, [](const SuggestionAdded &v) { return encode(v); }, [](Tok &t, const SuggestionAdded &v) {
                                    t.u(v.version);
                                    dumpSuggestion(t, v.suggestion);
                                }));
    add("suggestion_removed", makeDecoder<SuggestionRemoved>(
                                  decodeSuggestionRemoved, [](const SuggestionRemoved &v) { return encode(v); },
                                  [](Tok &t, const SuggestionRemoved &v) { t.u(v.version).u(v.suggestionId).u(quint8(v.end)); }));
    add("notice", makeDecoder<Notice>(
                      decodeNotice, [](const Notice &v) { return encode(v); }, [](Tok &t, const Notice &v) { t.s(v.memberName).u(quint8(v.action)); }));
    add("probe", makeDecoder<Probe>(
                     decodeProbe, [](const Probe &v) { return encode(v); }, [](Tok &t, const Probe &v) {
                         t.u(v.samples.size());
                         for (const ProbeSample &sample : v.samples) {
                             t.s(sample.songId).s(sample.title).s(sample.artist);
                         }
                     }));
    add("result", makeDecoder<SessionMessages::Result>(
                      decodeResult, [](const SessionMessages::Result &v) { return encode(v); },
                      [](Tok &t, const SessionMessages::Result &v) { t.u(v.requestId).u(quint8(v.result)).s(v.winnerName); }));

    add("ping", makeDecoder<PingMessage>(
                    SyncWire::decodePing, [](const PingMessage &v) { return SyncWire::encode(v); }, [](Tok &t, const PingMessage &v) { t.i(v.t1); }));
    add("pong", makeDecoder<PongMessage>(
                    SyncWire::decodePong, [](const PongMessage &v) { return SyncWire::encode(v); },
                    [](Tok &t, const PongMessage &v) { t.i(v.t1).i(v.t2).i(v.t3); }));
    add("state", makeDecoder<StateMessage>(
                     SyncWire::decodeState, [](const StateMessage &v) { return SyncWire::encode(v); },
                     [](Tok &t, const StateMessage &v) { t.u(v.seq).s(v.trackId).i(v.positionNs).i(v.hostTimeNs).f(v.playing).d(v.speed); }));

    // The sanitizer of the group name. The bytes are the UTF-16 units of the input, big-endian.
    add("sanitize", [](const QByteArray &bytes) {
        Verdict verdict;
        verdict.ok = true;
        Tok t;
        t.s(Discovery::sanitizeGroupName(unitsToText(bytes)));
        verdict.dump = t.str();
        verdict.canonical = bytes;
        return verdict;
    });
    return kinds;
}

// ---------------------------------------------------------------------------------------------------------
// Instances.
QString repeated(int count, QChar unit)
{
    return QString(count, unit);
}

QString astral(int pairs)
{
    QString text;
    for (int i = 0; i < pairs; ++i) {
        text += QString::fromUcs4(U"\U0001F600");
    }
    return text;
}

QList<QString> texts()
{
    return {QString(),
            QStringLiteral(""),
            QStringLiteral("a"),
            QStringLiteral("Sam"),
            QStringLiteral("Ünïcödé"),
            QStringLiteral("日本語"),
            QString::fromUcs4(U"\U0001F600 emoji"),
            QString(QChar(0xD800)),
            QString(QChar(0xDC00)) + QStringLiteral("x"),
            QStringLiteral("a") + QChar(0) + QStringLiteral("b"),
            QStringLiteral("tab\there"),
            QStringLiteral(" lead"),
            QStringLiteral("trail "),
            QStringLiteral("zero​width"),
            QStringLiteral("￿")};
}

SongInfo song(const QString &id, const QString &title = {}, const QString &artist = {}, const QString &album = {}, qint64 durationMs = 0)
{
    return {id, title, artist, album, durationMs};
}

QList<SongInfo> songs()
{
    const qint64 maxDuration = SessionLimits::maxSongDurationMs;
    return {song(QStringLiteral("1")),
            song(QStringLiteral("song-1"), QStringLiteral("Title"), QStringLiteral("Artist"), QStringLiteral("Album"), 200'440),
            song(QString(), QString(), QString(), QString(), 0),
            song(QStringLiteral(""), QStringLiteral(""), QStringLiteral(""), QStringLiteral(""), 0),
            song(repeated(64, u'i'), repeated(200, u't'), repeated(200, u'a'), repeated(200, u'b'), maxDuration),
            song(repeated(65, u'i')),
            song(QStringLiteral("a"), repeated(201, u't')),
            song(QStringLiteral("a"), {}, repeated(201, u'a')),
            song(QStringLiteral("a"), {}, {}, repeated(201, u'b')),
            song(QStringLiteral("a"), {}, {}, {}, -1),
            song(QStringLiteral("a"), {}, {}, {}, maxDuration + 1),
            song(QStringLiteral("a"), {}, {}, {}, std::numeric_limits<qint64>::max()),
            song(QStringLiteral("a"), {}, {}, {}, std::numeric_limits<qint64>::min()),
            song(QStringLiteral("é日"), QString::fromUcs4(U"\U0001F600"), QString(QChar(0xD800)), QStringLiteral("x"), 1),
            song(astral(32), astral(100), astral(100), astral(100), 12345)};
}

const QList<quint64> edgeU64 = {0, 1, 255, 256, 0xFFFFFFFFULL, 0x100000000ULL, 0x7FFFFFFFFFFFFFFFULL, 0xFFFFFFFFFFFFFFFFULL};
const QList<qint64> edgeI64 = {0, 1, -1, 5'000'000'000LL, std::numeric_limits<qint64>::max(), std::numeric_limits<qint64>::min()};

QueueItem item(quint64 id, const SongInfo &s, const QString &addedBy)
{
    return {id, s, addedBy};
}

QByteArray patterned(int size, int seed)
{
    QByteArray bytes(size, Qt::Uninitialized);
    for (int i = 0; i < size; ++i) {
        bytes[i] = char((i * 7 + seed) & 0xFF);
    }
    return bytes;
}

GroupState typicalState()
{
    GroupState state;
    state.groupName = QStringLiteral("Friday");
    state.mode = GroupMode::HostControl;
    state.version = 12;
    state.queue = {item(1, song(QStringLiteral("a"), QStringLiteral("Title"), QStringLiteral("Artist"), QStringLiteral("Album"), 185'000), QStringLiteral("Sam")),
                   item(2, song(QStringLiteral("b")), QString())};
    state.currentItemId = 1;
    state.playing = true;
    state.positionNs = 123'456'789'012;
    state.shuffle = true;
    state.repeat = RepeatMode::All;
    state.upcomingItemId = 2;
    state.advanced = true;
    state.members = {{0, QStringLiteral("Host")}, {3, QStringLiteral("Sam")}};
    state.suggestions = {{4, 3, QStringLiteral("Sam"), song(QStringLiteral("c"))}};
    return state;
}

std::map<QString, QList<QByteArray>> makeInstances()
{
    using namespace SessionWire;
    std::map<QString, QList<QByteArray>> all;
    const QList<QString> t = texts();
    const QList<SongInfo> s = songs();
    const QByteArray protocol("araeplay/4 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21");
    const auto at = [](const auto &list, int index) { return list.at(index % list.size()); };

    // Handshake: join, hello, frames.
    const QList<QByteArray> blobs = {QByteArray(), QByteArray(""), QByteArray("a"), protocol, patterned(16, 1), QByteArray(16, '\xff'), patterned(1000, 3)};
    for (int i = 0; i < blobs.size(); ++i) {
        all[QStringLiteral("join")].append(GroupWire::encodeJoin({at(blobs, i), at(blobs, i + 3)}));
        all[QStringLiteral("hello_frame")].append(GroupWire::encodeHello({at(blobs, i), at(blobs, i + 1), at(blobs, i + 2), at(blobs, i + 3)}));
    }
    all[QStringLiteral("join")].prepend(GroupWire::encodeJoin({protocol, patterned(16, 1)}));
    all[QStringLiteral("hello_frame")].prepend(GroupWire::encodeHello({protocol, patterned(16, 1), patterned(16, 2), patterned(16, 3)}));
    for (const auto type : {GroupWire::HandshakeType::Join, GroupWire::HandshakeType::Hello, GroupWire::HandshakeType::Pake, GroupWire::HandshakeType::Confirm}) {
        for (const QByteArray &body : {QByteArray(), QByteArray("a"), patterned(32, 5), patterned(1023, 9)}) {
            all[QStringLiteral("handshake")].append(GroupWire::encodeHandshake(type, body));
        }
    }
    for (const QByteArray &raw : {QByteArray(), QByteArray("\x00", 1), QByteArray("\x05zz", 3), QByteArray("\xff", 1)}) {
        all[QStringLiteral("handshake")].append(raw);
    }
    for (const QByteArray &raw : {QByteArray(), QByteArray("\x01", 1), QByteArray("\x20payload", 8), QByteArray("\x00", 1), patterned(300, 2)}) {
        all[QStringLiteral("plaintext")].append(raw);
    }

    // Session messages.
    for (const QString &text : t) {
        all[QStringLiteral("hello")].append(encode(SessionMessages::Hello{text}));
    }
    for (const int units : {63, 64, 65}) {
        all[QStringLiteral("hello")].append(encode(SessionMessages::Hello{repeated(units, u'n')}));
    }
    all[QStringLiteral("hello")].append(encode(SessionMessages::Hello{astral(32)}));
    all[QStringLiteral("hello")].append(encode(SessionMessages::Hello{astral(33)}));

    int index = 0;
    for (int kind = 1; kind <= 18; ++kind, ++index) {
        Command c;
        c.kind = CommandKind(kind);
        c.id = at(edgeU64, index);
        c.targetId = at(edgeU64, index + 3);
        c.placement = Placement(index % 4);
        c.positionNs = at(edgeI64, index);
        c.flag = index % 2 == 1;
        c.repeat = RepeatMode(index % 3);
        c.mode = GroupMode(1 + index % 2);
        c.song = at(s, index);
        c.stateSeen = index % 3 == 0;
        c.seenItemId = at(edgeU64, index + 5);
        c.seenPlaying = index % 4 == 1;
        all[QStringLiteral("command")].append(encode(CommandMessage{quint32(index * 40503), c}));
    }
    for (const SongInfo &one : s) {
        Command c;
        c.kind = CommandKind::Add;
        c.song = one;
        all[QStringLiteral("command")].append(encode(CommandMessage{0xFFFFFFFFu, c}));
    }

    {
        QList<QByteArray> &list = all[QStringLiteral("snapshot")];
        list.append(encode(Snapshot{typicalState(), 3, QStringLiteral("Sam")}));
        list.append(encode(Snapshot{}));
        list.append(encode(Snapshot{GroupState{}, 0xFFFFFFFFu, QString()}));
        const QList<QString> names = {QString(),
                                      QStringLiteral(""),
                                      QStringLiteral("Friday é"),
                                      repeated(250, u'x'),
                                      repeated(251, u'x'),
                                      repeated(125, QChar(0x00E9)),
                                      repeated(126, QChar(0x00E9)),
                                      astral(62),
                                      astral(63),
                                      QStringLiteral(" Friday"),
                                      QStringLiteral("Friday "),
                                      QStringLiteral("Fri\nday"),
                                      QStringLiteral("Fri\x01") + QStringLiteral("day"),
                                      QStringLiteral("Fri​day"),
                                      QStringLiteral("a") + QChar(0) + QStringLiteral("b"),
                                      QString(QChar(0xD800)),
                                      QStringLiteral("x") + QChar(0xDC00),
                                      QStringLiteral("a b"),
                                      QStringLiteral(" Friday　"),
                                      QStringLiteral("a￿b"),
                                      QStringLiteral("a͸b"),
                                      repeated(251, u'x').left(250) + QStringLiteral(" ")};
        for (const QString &name : names) {
            Snapshot snapshot;
            snapshot.state.groupName = name;
            list.append(encode(snapshot));
        }
        for (const int count : {SessionLimits::maxQueueItems, SessionLimits::maxQueueItems + 1}) {
            Snapshot snapshot;
            for (int i = 0; i < count; ++i) {
                snapshot.state.queue.append(item(quint64(i + 1), song(QStringLiteral("a")), QString()));
            }
            list.append(encode(snapshot));
        }
        for (const int count : {SessionLimits::maxMembers, SessionLimits::maxMembers + 1}) {
            Snapshot snapshot;
            for (int i = 0; i < count; ++i) {
                snapshot.state.members.append({quint32(i), QStringLiteral("m%1").arg(i)});
            }
            list.append(encode(snapshot));
        }
        for (const int count : {SessionLimits::maxSuggestions, SessionLimits::maxSuggestions + 1}) {
            Snapshot snapshot;
            for (int i = 0; i < count; ++i) {
                snapshot.state.suggestions.append({quint64(i + 1), 1, QString(), song(QStringLiteral("a"))});
            }
            list.append(encode(snapshot));
        }
        for (const SongInfo &one : s) {
            Snapshot snapshot;
            snapshot.state.queue = {item(7, one, repeated(64, u'n'))};
            list.append(encode(snapshot));
        }
        for (const int units : {64, 65}) {
            Snapshot snapshot;
            snapshot.state.queue = {item(1, song(QStringLiteral("a")), repeated(units, u'n'))};
            snapshot.state.suggestions = {{1, 2, repeated(units, u'm'), song(QStringLiteral("b"))}};
            snapshot.state.members = {{0, repeated(units, u'h')}};
            snapshot.selfName = repeated(units, u's');
            list.append(encode(snapshot));
        }
        // The state of a full group with the largest strings, as far as the frame allows.
        Snapshot full;
        full.state = typicalState();
        full.state.queue = {item(1, s.at(4), repeated(64, u'n')), item(2, s.at(14), repeated(64, u'n'))};
        list.append(encode(full));
    }

    for (int i = 0; i < 12; ++i) {
        all[QStringLiteral("queue_insert")].append(encode(QueueInsert{at(edgeU64, i), at(edgeU64, i + 2), item(at(edgeU64, i + 4), at(s, i), at(t, i))}));
        all[QStringLiteral("queue_remove")].append(encode(QueueRemove{at(edgeU64, i), at(edgeU64, i + 1)}));
        all[QStringLiteral("queue_move")].append(encode(QueueMove{at(edgeU64, i), at(edgeU64, i + 1), at(edgeU64, i + 3)}));
        all[QStringLiteral("queue_clear")].append(encode(QueueClear{at(edgeU64, i)}));
        all[QStringLiteral("suggestion_added")].append(encode(SuggestionAdded{at(edgeU64, i), {at(edgeU64, i + 1), quint32(at(edgeU64, i + 2)), at(t, i), at(s, i)}}));
        all[QStringLiteral("notice")].append(encode(Notice{at(t, i), NoticeAction(1 + i % 6)}));
        all[QStringLiteral("result")].append(encode(SessionMessages::Result{quint32(at(edgeU64, i)), CommandResult(i % 13), at(t, i)}));
    }
    for (int i = 0; i < 9; ++i) {
        SessionMessages::Playback playback;
        playback.version = at(edgeU64, i);
        playback.currentItemId = at(edgeU64, i + 2);
        playback.playing = i % 2 == 0;
        playback.positionNs = at(edgeI64, i);
        playback.shuffle = i % 3 == 0;
        playback.repeat = RepeatMode(i % 3);
        playback.upcomingItemId = at(edgeU64, i + 5);
        playback.advanced = i % 4 == 0;
        all[QStringLiteral("playback")].append(encode(playback));
    }
    for (int i = 0; i < 4; ++i) {
        all[QStringLiteral("mode_changed")].append(encode(ModeChanged{at(edgeU64, i * 2), GroupMode(1 + i % 2)}));
    }
    for (const int count : {0, 1, 2, 9, 10}) {
        Members members;
        members.version = quint64(count);
        for (int i = 0; i < count; ++i) {
            members.members.append({quint32(i * 1000), at(t, i)});
        }
        all[QStringLiteral("members")].append(encode(members));
    }
    for (int i = 1; i <= 3; ++i) {
        all[QStringLiteral("suggestion_removed")].append(encode(SuggestionRemoved{quint64(i), quint64(i * 3), SuggestionEnd(i)}));
    }
    for (int count = 0; count <= SessionLimits::maxProbeSamples + 1; ++count) {
        Probe probe;
        for (int i = 0; i < count; ++i) {
            probe.samples.append({at(s, i + count).songId, at(s, i + 1).title, at(s, i + 2).artist});
        }
        all[QStringLiteral("probe")].append(encode(probe));
    }
    all[QStringLiteral("probe")].append(encode(Probe{{{repeated(64, u'i'), repeated(200, u't'), repeated(200, u'a')}}}));
    all[QStringLiteral("probe")].append(encode(Probe{{{repeated(65, u'i'), {}, {}}}}));

    // Clock sync.
    for (const qint64 value : edgeI64) {
        all[QStringLiteral("ping")].append(SyncWire::encode(PingMessage{value}));
        all[QStringLiteral("pong")].append(SyncWire::encode(PongMessage{value, -value, value / 3}));
    }
    const QList<double> speeds = {1.0, 0.99, 0.0, -0.0, 1.5, 4.9e-324, 1.7976931348623157e308, std::numeric_limits<double>::infinity(),
                                  -std::numeric_limits<double>::infinity(), std::numeric_limits<double>::quiet_NaN()};
    for (int i = 0; i < 12; ++i) {
        StateMessage state;
        state.seq = at(edgeU64, i);
        state.trackId = at(t, i);
        state.positionNs = at(edgeI64, i);
        state.hostTimeNs = at(edgeI64, i + 1);
        state.playing = i % 2 == 0;
        state.speed = at(speeds, i);
        all[QStringLiteral("state")].append(SyncWire::encode(state));
    }
    // A track id with a short text first: the mutations of every byte reach the flag byte.
    all[QStringLiteral("state")].prepend(SyncWire::encode(StateMessage{7, QStringLiteral("ab"), 5'000'000'000, 9'000'000'000, true, 0.99}));

    // The sanitizer: the units of the input.
    for (const QString &text : t) {
        all[QStringLiteral("sanitize")].append(textToUnits(text));
    }
    return all;
}

// ---------------------------------------------------------------------------------------------------------
// Cuts and changes of bytes.
QList<QByteArray> mutations(const QByteArray &good, bool everyByte, Lcg &random)
{
    QList<QByteArray> out;
    const int size = int(good.size());
    const bool large = size > 400;
    if (size <= 40) {
        for (int length = 0; length < size; ++length) {
            out.append(good.left(length));
        }
    } else {
        for (const int length : {0, 1, size - 1, size - 2}) {
            if (!large || length != 1) {
                out.append(good.left(length));
            }
        }
        for (int i = 0; i < (large ? 1 : 12); ++i) {
            out.append(good.left(int(random.below(quint32(size)))));
        }
    }
    out.append(QByteArray(good).append('x'));
    if (!large) {
        out.append(QByteArray(good).append('\0'));
    }
    if (everyByte && size <= 160) {
        for (int position = 0; position < size; ++position) {
            for (const char value : {'\x02', '\xff'}) {
                QByteArray changed = good;
                changed[position] = value;
                out.append(changed);
            }
        }
    } else if (size > 0) {
        static const quint8 values[] = {0x00, 0x01, 0x02, 0x7F, 0x80, 0xFE, 0xFF};
        for (int i = 0; i < (large ? 1 : 10); ++i) {
            QByteArray changed = good;
            changed[int(random.below(quint32(size)))] = char(random.below(3) == 0 ? random.below(256) : values[random.below(7)]);
            out.append(changed);
        }
    }
    return out;
}

// ---------------------------------------------------------------------------------------------------------
// The tables of the sanitizer. The test is the one of `isRemoved` in src/group/discoveryrecord.cpp.
bool isRemovedCode(char32_t code)
{
    const QChar::Category category = QChar::category(code);
    return category == QChar::Other_Control || category == QChar::Other_Format || category == QChar::Separator_Line
        || category == QChar::Separator_Paragraph || category == QChar::Other_Surrogate || category == QChar::Other_NotAssigned;
}

QList<std::pair<char32_t, char32_t>> removedRanges()
{
    QList<std::pair<char32_t, char32_t>> ranges;
    for (char32_t code = 0; code <= 0x10FFFF; ++code) {
        if (!isRemovedCode(code)) {
            continue;
        }
        if (!ranges.isEmpty() && ranges.last().second + 1 == code) {
            ranges.last().second = code;
        } else {
            ranges.append({code, code});
        }
    }
    return ranges;
}

void writeTables()
{
    QByteArray out;
    out += "// SPDX-License-Identifier: GPL-3.0-or-later\n";
    out += "// Made by golden/gen_golden.cpp (mode --tables) from Qt " + QByteArray(qVersion()) + ". Do not edit by hand.\n";
    out += "//\n";
    out += "// The tables of the sanitizer of the name of a group. They hold what `QChar::category` and `QChar::isSpace` of Qt say.\n";
    out += "// The Unicode version of Qt decides which code points are \"not assigned\". Make the tables again when Qt changes the Unicode version.\n\n";
    out += "/// The code points that the sanitizer removes: the categories Cc, Cf, Zl, Zp, Cs, and Cn. Ranges with the first and the last code point.\n";
    out += "#[rustfmt::skip]\n";
    out += "pub(crate) const REMOVED: &[(u32, u32)] = &[\n";
    const auto ranges = removedRanges();
    for (qsizetype i = 0; i < ranges.size(); ++i) {
        out += (i % 4 == 0 ? "    " : " ");
        out += QByteArray("(0x") + QByteArray::number(qulonglong(ranges[i].first), 16).rightJustified(4, '0') + ", 0x"
            + QByteArray::number(qulonglong(ranges[i].second), 16).rightJustified(4, '0') + "),";
        if (i % 4 == 3 || i + 1 == ranges.size()) {
            out += "\n";
        }
    }
    out += "];\n\n";
    out += "/// The UTF-16 units for which `QChar::isSpace` is true. `QString::trimmed` removes them at both ends. Sorted.\n";
    out += "#[rustfmt::skip]\n";
    out += "pub(crate) const SPACES: &[u16] = &[";
    int column = 0;
    for (quint32 unit = 0; unit <= 0xFFFF; ++unit) {
        if (!QChar(char16_t(unit)).isSpace()) {
            continue;
        }
        out += (column++ % 8 == 0 ? "\n    0x" : " 0x") + QByteArray::number(unit, 16).rightJustified(4, '0') + ",";
    }
    out += "\n];\n";
    std::fwrite(out.constData(), 1, size_t(out.size()), stdout);
}

// ---------------------------------------------------------------------------------------------------------
// Sanitizer cases: the code points around each range of the tables, white space, and random texts.
QList<QByteArray> sanitizeCases(Lcg &random)
{
    QList<QString> cases;
    const auto ranges = removedRanges();
    for (const auto &range : ranges) {
        for (const char32_t code : std::initializer_list<char32_t>{range.first - 1, range.first, range.second, range.second + 1}) {
            if (code > 0x10FFFF || code == char32_t(-1)) {
                continue;
            }
            // The character alone, and between two letters. A lone surrogate cannot be in a UCS-4 string.
            const QString one = QString::fromUcs4(&code, 1);
            cases.append(QStringLiteral("a") + one + QStringLiteral("b"));
        }
    }
    // Texts that are only white space or only removed characters: is the result null or empty?
    cases << QStringLiteral(" ") << QStringLiteral("   ") << QStringLiteral("\u00A0") << QStringLiteral("\u3000\u2000") << QStringLiteral("\u200B")
          << QStringLiteral(" \u200B ") << QStringLiteral("\n") << QString(300, QLatin1Char(' ')) << QString::fromUcs4(U"\U0001F600");
    for (quint32 unit = 0; unit <= 0xFFFF; ++unit) {
        if (QChar(char16_t(unit)).isSpace()) {
            const QString one = QString(QChar(char16_t(unit)));
            cases.append(one + QStringLiteral("x") + one);
            cases.append(QStringLiteral("a") + one + QStringLiteral("b"));
        }
    }
    for (int i = 0; i < 800; ++i) {
        QString text;
        const int length = int(random.below(12));
        for (int j = 0; j < length; ++j) {
            const quint32 pick = random.below(10);
            if (pick < 3) {
                text += QChar(char16_t(0x20 + random.below(0x5F))); // printable ASCII
            } else if (pick < 5) {
                text += QChar(char16_t(random.below(0x10000))); // any unit, also surrogates
            } else if (pick < 7) {
                const char32_t code = 0x10000 + random.below(0x100000);
                text += QString::fromUcs4(&code, 1);
            } else if (pick < 8) {
                text += QChar(char16_t(0x2000 + random.below(0x30))); // spaces and format characters
            } else {
                text += QChar(char16_t(random.below(0x100)));
            }
        }
        cases.append(text);
    }
    // The cut at 250 bytes of UTF-8 with characters of two, three, and four bytes.
    for (int i = 0; i < 150; ++i) {
        QString text;
        int bytes = 0;
        const int target = 240 + int(random.below(20));
        while (bytes < target) {
            const quint32 pick = random.below(4);
            char32_t code = U'x';
            int size = 1;
            if (pick == 1) {
                code = 0x00E9;
                size = 2;
            } else if (pick == 2) {
                code = 0x65E5;
                size = 3;
            } else if (pick == 3) {
                code = 0x1F600;
                size = 4;
            }
            text += QString::fromUcs4(&code, 1);
            bytes += size;
            if (random.below(20) == 0) {
                text += QLatin1Char(' ');
                bytes += 1;
            }
        }
        cases.append(text);
    }
    QList<QByteArray> out;
    for (const QString &text : cases) {
        out.append(textToUnits(text));
    }
    return out;
}

// ---------------------------------------------------------------------------------------------------------
QByteArray hexOrDash(const QByteArray &bytes)
{
    return bytes.isEmpty() ? QByteArray("-") : bytes.toHex();
}

QByteArray line(const QString &kind, const QByteArray &bytes, const Verdict &verdict)
{
    QByteArray out;
    if (!verdict.ok) {
        out = "fail " + kind.toLatin1() + " " + hexOrDash(bytes) + " " + verdict.message.toUtf8();
    } else if (verdict.canonical == bytes) {
        out = "ok " + kind.toLatin1() + " " + hexOrDash(bytes) + " " + verdict.dump.toLatin1();
    } else {
        out = "lenient " + kind.toLatin1() + " " + hexOrDash(bytes) + " " + hexOrDash(verdict.canonical) + " " + verdict.dump.toLatin1();
    }
    out += '\n';
    return out;
}

int generate()
{
    const auto kinds = makeKinds();
    const auto instances = makeInstances();
    for (const auto &[kind, decoder] : kinds) {
        // A seed from the name of the kind (qHash is different in every process).
        quint32 seed = 1;
        for (const QChar unit : kind) {
            seed = seed * 31 + unit.unicode();
        }
        Lcg random(seed);
        QList<QByteArray> cases;
        QSet<QByteArray> seen;
        const auto add = [&](const QByteArray &bytes) {
            if (!seen.contains(bytes)) {
                seen.insert(bytes);
                cases.append(bytes);
            }
        };
        if (kind == QLatin1String("sanitize")) {
            for (const QByteArray &bytes : instances.at(kind)) {
                add(bytes);
            }
            for (const QByteArray &bytes : sanitizeCases(random)) {
                add(bytes);
            }
        } else {
            const QList<QByteArray> &list = instances.at(kind);
            for (qsizetype i = 0; i < list.size(); ++i) {
                add(list.at(i));
                for (const QByteArray &changed : mutations(list.at(i), i == 0, random)) {
                    add(changed);
                }
            }
            for (int i = 0; i < 25; ++i) {
                QByteArray bytes(int(random.below(65)), Qt::Uninitialized);
                for (char &byte : bytes) {
                    byte = char(random.below(256));
                }
                add(bytes);
            }
        }
        for (const QByteArray &bytes : cases) {
            const QByteArray text = line(kind, bytes, decoder(bytes));
            std::fwrite(text.constData(), 1, size_t(text.size()), stdout);
        }
    }
    return 0;
}

int check(const QString &path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        std::fprintf(stderr, "Cannot open %s\n", qPrintable(path));
        return 2;
    }
    const auto kinds = makeKinds();
    int lines = 0;
    int bad = 0;
    int number = 0;
    while (!file.atEnd()) {
        const QByteArray raw = file.readLine().trimmed();
        ++number;
        if (raw.isEmpty()) {
            continue;
        }
        ++lines;
        const QByteArrayList parts = raw.split(' ');
        const auto complain = [&](const char *what) {
            if (++bad <= 20) {
                std::fprintf(stderr, "Line %d (%s): %s\n", number, parts.value(1).constData(), what);
            }
        };
        const QString verdictName = QString::fromLatin1(parts.value(0));
        const auto kind = kinds.find(QString::fromLatin1(parts.value(1)));
        if (kind == kinds.end() || parts.size() < 3) {
            complain("unknown kind or short line");
            continue;
        }
        const QByteArray bytes = parts.at(2) == "-" ? QByteArray() : QByteArray::fromHex(parts.at(2));
        const Verdict verdict = kind->second(bytes);
        const QByteArray rest = parts.mid(verdictName == QLatin1String("lenient") ? 4 : 3).join(' ');
        if (verdictName == QLatin1String("fail")) {
            if (verdict.ok) {
                complain("the C++ decoder accepts what Rust rejects");
            } else if (!rest.isEmpty() && verdict.message.toUtf8() != rest) {
                complain(qPrintable(QStringLiteral("other message: C++ says \"%1\", Rust says \"%2\"").arg(verdict.message, QString::fromUtf8(rest))));
            }
            continue;
        }
        if (!verdict.ok) {
            complain("the C++ decoder rejects what Rust accepts");
        } else if (verdict.dump.toLatin1() != rest) {
            complain(qPrintable(QStringLiteral("other fields: C++ says \"%1\"").arg(verdict.dump.left(300))));
        } else if (verdictName == QLatin1String("ok") && verdict.canonical != bytes) {
            complain("the C++ encoder gives other bytes for the fields");
        } else if (verdictName == QLatin1String("lenient") && hexOrDash(verdict.canonical) != parts.value(3)) {
            complain("the C++ encoder gives other canonical bytes for the fields");
        }
    }
    std::printf("%d lines checked, %d differ\n", lines, bad);
    return bad == 0 ? 0 : 1;
}
} // namespace

int main(int argc, char **argv)
{
    QCoreApplication app(argc, argv);
    qInstallMessageHandler(captureHandler);
    const QStringList args = app.arguments();
    if (args.size() == 2 && args.at(1) == QLatin1String("--tables")) {
        writeTables();
        return 0;
    }
    if (args.size() == 3 && args.at(1) == QLatin1String("--check")) {
        return check(args.at(2));
    }
    if (args.size() == 1) {
        return generate();
    }
    std::fprintf(stderr, "Usage: gen_golden [--tables | --check FILE]\n");
    return 2;
}
