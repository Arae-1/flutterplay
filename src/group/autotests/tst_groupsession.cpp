// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clock.h"
#include "group/discoveryrecord.h"
#include "group/groupguesttransport.h"
#include "group/groupsessionhost.h"
#include "group/groupsessionmember.h"
#include "group/grouphosttransport.h"
#include "group/groupwire.h"
#include "grouplogcapture.h"
#include "group/sessionmessages.h"
#include "group/sessiontransportlink.h"

#include <QSignalSpy>
#include <QTest>

#include <deque>
#include <functional>
#include <map>
#include <memory>

using namespace Araeplay;
using GroupWire::MessageType;
using namespace Qt::StringLiterals;

Q_DECLARE_METATYPE(Araeplay::CommandResult)
Q_DECLARE_METATYPE(Araeplay::Notice)
Q_DECLARE_METATYPE(Araeplay::Suggestion)
Q_DECLARE_METATYPE(Araeplay::SuggestionEnd)
Q_DECLARE_METATYPE(Araeplay::GroupMode)

namespace
{
SongInfo song(const QString &id)
{
    return {id, QStringLiteral("Title ") + id, QStringLiteral("Artist ") + id, QStringLiteral("Album ") + id};
}

Command command(CommandKind kind)
{
    Command c;
    c.kind = kind;
    return c;
}

Command add(const QString &id, Placement placement = Placement::End, quint64 target = 0)
{
    Command c = command(CommandKind::Add);
    c.song = song(id);
    c.placement = placement;
    c.targetId = target;
    return c;
}

Command withId(CommandKind kind, quint64 id)
{
    Command c = command(kind);
    c.id = id;
    return c;
}

Command move(quint64 id, Placement placement, quint64 target = 0)
{
    Command c = withId(CommandKind::Move, id);
    c.placement = placement;
    c.targetId = target;
    return c;
}

Command accept(quint64 id, Placement placement)
{
    Command c = withId(CommandKind::Accept, id);
    c.placement = placement;
    return c;
}

Command setMode(GroupMode mode)
{
    Command c = command(CommandKind::SetMode);
    c.mode = mode;
    return c;
}

Command seek(qint64 ns)
{
    Command c = command(CommandKind::Seek);
    c.positionNs = ns;
    return c;
}

Command suggest(const QString &id)
{
    Command c = command(CommandKind::Suggest);
    c.song = song(id);
    return c;
}

// The test network. The messages wait in a queue until pump() delivers them in the order of the sending.
// This is the order that the host sees, and it lets two members send before the host answers.
struct Outcome {
    CommandResult result = CommandResult::NotMember;
    QString winner;
};

class Net : public GroupSessionHost::Sender
{
public:
    struct Peer;

    explicit Net(GroupMode mode = GroupMode::Equal)
        : host(*this, {mode, QStringLiteral("Host"), &clock, [this](int count) { return sampler ? sampler(count) : QList<SongInfo>(); }, QStringLiteral("Friday")})
    {
    }

    Peer &join(const QString &name);
    void leave(quint32 id);
    void pump();
    CommandResult run(Peer &peer, const Command &c);
    /// Like run(), but the clock stays where it is, and the result has the name of the winner.
    Outcome fire(Peer &peer, const Command &c);

    void send(quint32 member, quint8 type, const QByteArray &payload) override
    {
        probesSent += type == quint8(MessageType::Probe) ? 1 : 0;
        m_packets.push_back({false, member, type, payload});
    }

    // The clock of the host. run() moves it past the conflict window, so a single command never conflicts.
    ManualClock clock;
    GroupSessionHost host;
    std::map<quint32, std::unique_ptr<Peer>> peers;
    // Test hooks: drop all messages of this type from the host.
    std::optional<quint8> dropType;
    // The library songs that the host gives for the probe, and the number of probe messages that it sent.
    std::function<QList<SongInfo>(int)> sampler;
    int probesSent = 0;

private:
    struct Packet {
        bool toHost;
        quint32 peer;
        quint8 type;
        QByteArray payload;
    };
    friend struct Peer;
    std::deque<Packet> m_packets;
    quint32 m_nextId = 1;
};

struct Net::Peer : GroupSessionMember::Sender {
    Peer(Net &net, quint32 id, const QString &name)
        : net(net)
        , id(id)
        , member(*this, name)
    {
        QObject::connect(&member, &GroupSessionMember::probeReceived, &member, [this](const QList<ProbeSample> &samples) { probes.append(samples); });
    }
    bool send(quint8 type, const QByteArray &payload) override
    {
        net.m_packets.push_back({true, id, type, payload});
        return true;
    }
    Net &net;
    quint32 id;
    GroupSessionMember member;
    QList<QList<ProbeSample>> probes; ///< The sample lists that the member received.
};

Net::Peer &Net::join(const QString &name)
{
    const quint32 id = m_nextId++;
    auto &peer = peers[id] = std::make_unique<Peer>(*this, id, name);
    peer->member.start();
    pump();
    return *peer;
}

void Net::leave(quint32 id)
{
    peers.erase(id);
    host.memberDisconnected(id);
    pump();
}

void Net::pump()
{
    while (!m_packets.empty()) {
        const Packet packet = m_packets.front();
        m_packets.pop_front();
        if (packet.toHost) {
            host.handleMessage(packet.peer, packet.type, packet.payload);
        } else if (const auto it = peers.find(packet.peer); it != peers.end() && packet.type != dropType) {
            it->second->member.handleMessage(packet.type, packet.payload);
        }
    }
}

CommandResult Net::run(Peer &peer, const Command &c)
{
    clock.advanceNs(2 * transportDebounceNs);
    return fire(peer, c).result;
}

Outcome Net::fire(Peer &peer, const Command &c)
{
    QSignalSpy spy(&peer.member, &GroupSessionMember::commandFinished);
    const quint32 request = peer.member.sendCommand(c);
    pump();
    if (spy.count() != 1 || spy.first().at(0).toUInt() != request) {
        return {};
    }
    return {spy.first().at(1).value<CommandResult>(), spy.first().at(2).toString()};
}

QList<quint64> ids(const GroupState &state)
{
    QList<quint64> result;
    for (const QueueItem &item : state.queue) {
        result.append(item.itemId);
    }
    return result;
}

QStringList songs(const GroupState &state)
{
    QStringList result;
    for (const QueueItem &item : state.queue) {
        result.append(item.song.songId);
    }
    return result;
}
} // namespace

class TestGroupSession : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<CommandResult>();
        qRegisterMetaType<Notice>();
        qRegisterMetaType<Suggestion>();
        qRegisterMetaType<SuggestionEnd>();
        qRegisterMetaType<GroupMode>();
    }

    void messagesSurviveTheEncoding()
    {
        using namespace SessionWire;
        Command c = add(QStringLiteral("a"), Placement::AfterItem, 9);
        c.positionNs = 5;
        c.flag = true;
        c.repeat = RepeatMode::One;
        c.mode = GroupMode::HostControl;
        const auto decoded = decodeCommand(encode(CommandMessage{7, c}));
        QVERIFY(decoded);
        QCOMPARE(decoded->requestId, 7u);
        QCOMPARE(decoded->command.song, c.song);
        QCOMPARE(decoded->command.placement, Placement::AfterItem);
        QCOMPARE(decoded->command.targetId, quint64(9));
        QCOMPARE(decoded->command.repeat, RepeatMode::One);
        QCOMPARE(decoded->command.mode, GroupMode::HostControl);
        QVERIFY(decoded->command.flag);
        QVERIFY(!decoded->command.stateSeen);

        Command guarded = command(CommandKind::Next);
        guarded.stateSeen = true;
        guarded.seenItemId = 77;
        guarded.seenPlaying = true;
        const auto seen = decodeCommand(encode(CommandMessage{8, guarded}));
        QVERIFY(seen);
        QVERIFY(seen->command.stateSeen);
        QCOMPARE(seen->command.seenItemId, quint64(77));
        QVERIFY(seen->command.seenPlaying);

        const auto lost = decodeResult(encode(Result{9, CommandResult::Stale, QStringLiteral("Sam")}));
        QVERIFY(lost);
        QCOMPARE(lost->result, CommandResult::Stale);
        QCOMPARE(lost->winnerName, QStringLiteral("Sam"));
        for (const CommandResult code : {CommandResult::PlayWins, CommandResult::SeekTaken}) {
            QCOMPARE(decodeResult(encode(Result{1, code, {}}))->result, code);
        }

        Snapshot snapshot;
        snapshot.state.groupName = QStringLiteral("Friday");
        snapshot.state.mode = GroupMode::HostControl;
        snapshot.state.version = 12;
        snapshot.state.queue = {{1, song(QStringLiteral("a")), QStringLiteral("Sam")}};
        snapshot.state.currentItemId = 1;
        snapshot.state.playing = true;
        snapshot.state.positionNs = 123'456'789'012;
        snapshot.state.shuffle = true;
        snapshot.state.repeat = RepeatMode::All;
        snapshot.state.members = {{0, QStringLiteral("Host")}, {3, QStringLiteral("Sam")}};
        snapshot.state.suggestions = {{4, 3, QStringLiteral("Sam"), song(QStringLiteral("b"))}};
        snapshot.selfId = 3;
        snapshot.selfName = QStringLiteral("Sam");
        const auto back = decodeSnapshot(encode(snapshot));
        QVERIFY(back);
        QCOMPARE(back->state, snapshot.state);
        QCOMPARE(back->selfId, 3u);
        QCOMPARE(back->selfName, QStringLiteral("Sam"));

        const auto notice = decodeNotice(encode(Notice{QStringLiteral("Sam"), NoticeAction::Seek}));
        QVERIFY(notice);
        QCOMPARE(notice->action, NoticeAction::Seek);
        QVERIFY(decodePlayback(encode(Playback{3, 1, true, 5, false, RepeatMode::One})));
        QVERIFY(decodeResult(encode(Result{1, CommandResult::ItemGone, {}})));
    }

    void aGroupNameWithForbiddenCharactersOrTooLongIsRejected()
    {
        using namespace SessionWire;
        GroupLogCapture log;
        const QList<QString> bad = {QStringLiteral("Fri\nday"), QStringLiteral("Fri\x01") + QStringLiteral("day"), QStringLiteral("Fri\u200Bday"),
                                    QStringLiteral(" Friday"), QString(SessionLimits::maxGroupNameUnits + 1, QLatin1Char('x')),
                                    QString(Discovery::maxNameBytes / 2 + 1, QChar(0x00E9))};
        for (const QString &name : bad) {
            Snapshot snapshot;
            snapshot.state.groupName = name;
            QVERIFY2(!decodeSnapshot(encode(snapshot)), qPrintable(name));
        }
        QVERIFY2(log.text().contains(QStringLiteral("the name of the group has characters that are not allowed")), qPrintable(log.text()));
        QVERIFY2(log.text().contains(QStringLiteral("a text is longer than the limit")), qPrintable(log.text()));
        Snapshot good;
        good.state.groupName = QStringLiteral("Friday \u00E9");
        QVERIFY(decodeSnapshot(encode(good)));
    }

    void theHostCleansTheGroupNameAndKeepsItApartFromTheHostName()
    {
        Net net;
        QCOMPARE(net.host.state().groupName, QStringLiteral("Friday"));
        GroupSessionHost host(net, {GroupMode::Equal, QStringLiteral("Alex"), nullptr, {}, QStringLiteral(" Fri\nday ")});
        QCOMPARE(host.state().groupName, QStringLiteral("Friday"));
        QCOMPARE(host.state().members.first().name, QStringLiteral("Alex"));
    }

    void aMessageThatCannotBeReadIsLoggedWithItsKindAndTheProblem()
    {
        using namespace SessionWire;
        GroupLogCapture log;

        Snapshot longTitle;
        longTitle.state.queue.append({1, song(QStringLiteral("a")), QString()});
        longTitle.state.queue[0].song.title = QString(SessionLimits::maxTextChars + 1, QLatin1Char('x'));
        QVERIFY(!decodeSnapshot(encode(longTitle)));
        QVERIFY2(log.text().contains(QStringLiteral("A message of the kind Snapshot cannot be read: a text is longer than the limit (at byte ")), qPrintable(log.text()));

        Snapshot badLength;
        badLength.state.queue.append({1, song(QStringLiteral("a")), QString()});
        badLength.state.queue[0].song.durationMs = SessionLimits::maxSongDurationMs + 1;
        QVERIFY(!decodeSnapshot(encode(badLength)));
        QVERIFY2(log.text().contains(QStringLiteral("the length of a song is outside the limits")), qPrintable(log.text()));

        const QByteArray result = encode(Result{1, CommandResult::Stale, QStringLiteral("Sam")});
        QVERIFY(!decodeResult(result.left(result.size() - 1)));
        QVERIFY2(log.text().contains(QStringLiteral("A message of the kind Result cannot be read: the data ends too early")), qPrintable(log.text()));
        QVERIFY(!decodeResult(QByteArray(result).append('x')));
        QVERIFY2(log.text().contains(QStringLiteral("1 bytes are left after the last field")), qPrintable(log.text()));
    }

    void theLengthOfASongSurvivesTheEncodingAndHasLimits()
    {
        using namespace SessionWire;
        SongInfo withLength = song(QStringLiteral("a"));
        withLength.durationMs = 200'440;
        Command command = add(QStringLiteral("a"));
        command.song = withLength;
        const auto back = decodeCommand(encode(CommandMessage{1, command}));
        QVERIFY(back);
        QCOMPARE(back->command.song.durationMs, 200'440);

        for (const qint64 wrong : {qint64(-1), SessionLimits::maxSongDurationMs + 1}) {
            command.song.durationMs = wrong;
            QVERIFY(!command.song.isValid());
            QVERIFY(!decodeCommand(encode(CommandMessage{1, command})));
        }
        command.song.durationMs = SessionLimits::maxSongDurationMs;
        QVERIFY(command.song.isValid());
        QVERIFY(decodeCommand(encode(CommandMessage{1, command})));

        // The host keeps the length that a member sent, and every member sees it.
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        command.song.durationMs = 185'000;
        QCOMPARE(net.run(sam, command), CommandResult::Ok);
        QCOMPARE(net.host.state().queue.last().song.durationMs, 185'000);
        QCOMPARE(sam.member.state().queue.last().song.durationMs, 185'000);
    }

    void probeSurvivesTheEncodingAndHasLimits()
    {
        using namespace SessionWire;
        const Probe probe{{{QStringLiteral("a"), QStringLiteral("Title"), QStringLiteral("Artist")}, {QStringLiteral("b"), {}, {}}}};
        const auto back = decodeProbe(encode(probe));
        QVERIFY(back);
        QCOMPARE(back->samples, probe.samples);
        QVERIFY(decodeProbe(encode(Probe{})));

        Probe full;
        for (int i = 0; i < SessionLimits::maxProbeSamples; ++i) {
            full.samples.append({QString::number(i), {}, {}});
        }
        QVERIFY(decodeProbe(encode(full)));
        full.samples.append({QStringLiteral("x"), {}, {}});
        QVERIFY(!decodeProbe(encode(full)));

        const QByteArray good = encode(probe);
        QVERIFY(!decodeProbe(QByteArray(good).append('x')));
        QVERIFY(!decodeProbe(good.left(good.size() - 1)));
        QVERIFY(!decodeProbe(encode(Probe{{{QString(SessionLimits::maxSongIdChars + 1, QLatin1Char('x')), {}, {}}}})));
        QVERIFY(!decodeProbe(encode(Probe{{{QStringLiteral("a"), QString(SessionLimits::maxTextChars + 1, QLatin1Char('x')), {}}}})));
        QVERIFY(!decodeProbe(encode(Probe{{{QStringLiteral("a"), {}, QString(SessionLimits::maxTextChars + 1, QLatin1Char('x'))}}})));
    }

    void probeTakesSongsOfTheQueueFirst()
    {
        Net net;
        net.sampler = [](int count) {
            QList<SongInfo> library;
            for (int i = 0; i < count; ++i) {
                library.append(song(QStringLiteral("lib%1").arg(i)));
            }
            return library;
        };
        // The queue has 2 songs, one of them twice. The library gives the rest, up to 5 samples.
        QCOMPARE(net.host.applyCommand(hostMemberId, add(QStringLiteral("q1"))), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, add(QStringLiteral("q2"))), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, add(QStringLiteral("q1"))), CommandResult::Ok);
        auto &sam = net.join(QStringLiteral("Sam"));
        QCOMPARE(sam.probes.size(), 1);
        QStringList probed;
        for (const ProbeSample &sample : sam.probes.first()) {
            probed.append(sample.songId);
        }
        QCOMPARE(probed, (QStringList{u"q1"_s, u"q2"_s, u"lib0"_s, u"lib1"_s, u"lib2"_s}));
        QCOMPARE(sam.probes.first().first().title, song(QStringLiteral("q1")).title);
    }

    void probeAsksTheLibraryOnlyForTheMissingSongs()
    {
        Net net;
        int asked = -1;
        net.sampler = [&asked](int count) {
            asked = count;
            return QList<SongInfo>{};
        };
        for (int i = 0; i < 8; ++i) {
            net.host.applyCommand(hostMemberId, add(QStringLiteral("q%1").arg(i)));
        }
        auto &sam = net.join(QStringLiteral("Sam"));
        // 8 queue songs fill the probe. The library is not asked.
        QCOMPARE(asked, -1);
        QCOMPARE(sam.probes.first().size(), SessionLimits::maxProbeSamples);
    }

    void probeIsNotSentWithoutSongs()
    {
        Net net;
        auto &sam = net.join(QStringLiteral("Sam"));
        QCOMPARE(net.probesSent, 0);
        QVERIFY(sam.probes.isEmpty());
        // A sampler without songs gives the same result. The join works.
        net.sampler = [](int) { return QList<SongInfo>(); };
        auto &kim = net.join(QStringLiteral("Kim"));
        QCOMPARE(net.probesSent, 0);
        QVERIFY(kim.member.isJoined());
    }

    void probeSkipsInvalidAndRepeatedLibrarySongs()
    {
        Net net;
        net.sampler = [](int) {
            SongInfo noId;
            return QList<SongInfo>{noId, song(QStringLiteral("a")), song(QStringLiteral("a"))};
        };
        auto &sam = net.join(QStringLiteral("Sam"));
        QCOMPARE(sam.probes.first().size(), 1);
        QCOMPARE(sam.probes.first().first().songId, QStringLiteral("a"));
    }

    void badPayloadsAreRejected()
    {
        using namespace SessionWire;
        const QByteArray good = encode(CommandMessage{1, add(QStringLiteral("a"))});
        QVERIFY(decodeCommand(good));
        QVERIFY(!decodeCommand(QByteArray(good).append('x')));
        QVERIFY(!decodeCommand(good.left(good.size() - 1)));
        QVERIFY(!decodeCommand(QByteArray()));
        QVERIFY(!decodeCommand(QByteArray(5000, '\xff')));

        Command tooLong = add(QStringLiteral("a"));
        tooLong.song.title = QString(SessionLimits::maxTextChars + 1, QLatin1Char('x'));
        QVERIFY(!decodeCommand(encode(CommandMessage{1, tooLong})));

        // The encoder cannot write a kind that is outside the range. Change the kind byte (after the 4 bytes of the request id) of a good payload.
        QByteArray badKind = encode(CommandMessage{1, command(CommandKind::Play)});
        badKind[4] = char(200);
        QVERIFY(!decodeCommand(badKind));

        // A list length above the limit is refused before the list is read.
        Snapshot snapshot;
        for (int i = 0; i < SessionLimits::maxQueueItems + 1; ++i) {
            snapshot.state.queue.append({quint64(i + 1), song(QStringLiteral("a")), QString()});
        }
        QVERIFY(!decodeSnapshot(encode(snapshot)));
        QVERIFY(!decodeHello(encode(Hello{QString(100, QLatin1Char('x'))})));

        const QByteArray result = encode(Result{1, CommandResult::Stale, QStringLiteral("Sam")});
        QVERIFY(decodeResult(result));
        QVERIFY(!decodeResult(QByteArray(result).append('x')));
        QVERIFY(!decodeResult(result.left(result.size() - 1)));
        QVERIFY(!decodeResult(encode(Result{1, CommandResult::Stale, QString(100, QLatin1Char('x'))})));
        // The same for the result: change the byte (after the 4 bytes of the request id) to a value outside the range.
        QByteArray badResult = encode(Result{1, CommandResult::Ok, {}});
        badResult[4] = char(13);
        QVERIFY(!decodeResult(badResult));
    }

    void snapshotOfALateJoinerEqualsTheHostState()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        QVERIFY(sam.member.isJoined());
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            QCOMPARE(net.run(sam, add(id)), CommandResult::Ok);
        }
        QCOMPARE(net.run(sam, withId(CommandKind::PlayItem, net.host.state().queue.at(1).itemId)), CommandResult::Ok);
        QCOMPARE(net.run(sam, seek(42'000'000'000)), CommandResult::Ok);
        net.host.reportPosition(43'000'000'000);
        net.host.applyCommand(hostMemberId, command(CommandKind::SetShuffle));
        Command repeat = command(CommandKind::SetRepeat);
        repeat.repeat = RepeatMode::All;
        net.host.applyCommand(hostMemberId, repeat);
        net.pump();

        Net::Peer &late = net.join(QStringLiteral("Late"));
        net.pump();
        // The late joiner got the position that the host reported. Bring the others to the same version and compare.
        QCOMPARE(late.member.state().queue, net.host.state().queue);
        QCOMPARE(late.member.state().currentItemId, net.host.state().currentItemId);
        QCOMPARE(late.member.state().positionNs, 43'000'000'000);
        QCOMPARE(late.member.state().repeat, RepeatMode::All);
        QCOMPARE(late.member.state().members, net.host.state().members);
        QCOMPARE(late.member.state().version, net.host.state().version);
        QCOMPARE(late.member.state(), net.host.state());
        QCOMPARE(sam.member.state().members, net.host.state().members);
        QCOMPARE(sam.member.state().queue, net.host.state().queue);
        QCOMPARE(late.member.selfName(), QStringLiteral("Late"));
        QCOMPARE(late.member.state().groupName, QStringLiteral("Friday"));
        QCOMPARE(sam.member.state().groupName, QStringLiteral("Friday"));
        QCOMPARE(net.host.state().members.first().name, QStringLiteral("Host"));
        QCOMPARE(late.member.selfId(), late.id);
    }

    void versionsRiseByOneAndMembersFollow()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        quint64 version = net.host.state().version;
        const auto step = [&](quint64 expected) {
            version += expected;
            QCOMPARE(net.host.state().version, version);
            QCOMPARE(sam.member.state().version, version);
            QCOMPARE(kim.member.state().version, version);
            QCOMPARE(sam.member.state(), kim.member.state());
        };
        QCOMPARE(net.run(sam, add(QStringLiteral("a"))), CommandResult::Ok);
        step(1);
        QCOMPARE(net.run(kim, add(QStringLiteral("b"))), CommandResult::Ok);
        step(1);
        QCOMPARE(net.run(sam, move(net.host.state().queue.at(1).itemId, Placement::Front)), CommandResult::Ok);
        step(1);
        QCOMPARE(net.run(kim, command(CommandKind::Play)), CommandResult::Ok);
        step(1);
        // Removing the current item is a queue change and a playback change.
        QCOMPARE(net.run(sam, withId(CommandKind::Remove, net.host.state().currentItemId)), CommandResult::Ok);
        step(2);
        QCOMPARE(net.run(sam, command(CommandKind::Clear)), CommandResult::Ok);
        step(1);
        QCOMPARE(net.host.state().members.size(), 3);
        QVERIFY(net.host.state().queue.isEmpty());
    }

    void namesAreUnique()
    {
        Net net;
        QCOMPARE(net.join(QStringLiteral("Sam")).member.selfName(), QStringLiteral("Sam"));
        QCOMPARE(net.join(QStringLiteral("Sam")).member.selfName(), QStringLiteral("Sam 2"));
        QCOMPARE(net.join(QStringLiteral("sam")).member.selfName(), QStringLiteral("sam 3"));
        QCOMPARE(net.join(QStringLiteral("host")).member.selfName(), QStringLiteral("host 2"));
        QCOMPARE(net.join(QString()).member.selfName(), QStringLiteral("Member"));
        QCOMPARE(net.join(QStringLiteral("A\nB\x01")).member.selfName(), QStringLiteral("AB"));
        QCOMPARE(net.join(QString(100, QLatin1Char('x'))).member.selfName().size(), SessionLimits::maxNameChars);
    }

    void secondMemberGetsItemGoneInMode1()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.run(sam, add(id));
        }
        const quint64 itemB = net.host.state().queue.at(1).itemId;

        // Both send before the host answers. The host applies them in arrival order.
        QSignalSpy samSpy(&sam.member, &GroupSessionMember::commandFinished);
        QSignalSpy kimSpy(&kim.member, &GroupSessionMember::commandFinished);
        sam.member.sendCommand(withId(CommandKind::Remove, itemB));
        kim.member.sendCommand(move(itemB, Placement::Front));
        net.pump();
        QCOMPARE(samSpy.first().at(1).value<CommandResult>(), CommandResult::Ok);
        QCOMPARE(kimSpy.first().at(1).value<CommandResult>(), CommandResult::ItemGone);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("a"), QStringLiteral("c")}));

        // The target of an insert can be gone too, and so can the item of PlayItem.
        QCOMPARE(net.run(kim, add(QStringLiteral("d"), Placement::AfterItem, itemB)), CommandResult::ItemGone);
        QCOMPARE(net.run(kim, withId(CommandKind::PlayItem, itemB)), CommandResult::ItemGone);
        QCOMPARE(net.run(kim, withId(CommandKind::Remove, itemB)), CommandResult::ItemGone);
        QCOMPARE(sam.member.state(), net.host.state());
    }

    void memberDoesEverythingInMode1()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            QCOMPARE(net.run(sam, add(id)), CommandResult::Ok);
        }
        const QList<quint64> q = ids(net.host.state());
        QCOMPARE(net.run(sam, command(CommandKind::Next)), CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, q.at(0));
        QVERIFY(net.host.state().playing);
        QCOMPARE(net.run(sam, command(CommandKind::Next)), CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, q.at(1));
        QCOMPARE(net.run(sam, command(CommandKind::Previous)), CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, q.at(0));
        QCOMPARE(net.run(sam, command(CommandKind::Pause)), CommandResult::Ok);
        QVERIFY(!net.host.state().playing);
        QCOMPARE(net.run(sam, seek(5'000'000'000)), CommandResult::Ok);
        QCOMPARE(net.host.state().positionNs, 5'000'000'000);
        QCOMPARE(net.run(sam, seek(-1)), CommandResult::Invalid);
        QCOMPARE(net.run(sam, command(CommandKind::Play)), CommandResult::Ok);
        QVERIFY(net.host.state().playing);
        QCOMPARE(net.run(sam, move(q.at(0), Placement::End)), CommandResult::Ok);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("a")}));
        QCOMPARE(net.run(sam, move(q.at(2), Placement::AfterItem, q.at(1))), CommandResult::Ok);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("a")}));
        // The current item is "a", at the end. "Move after current" puts "c" behind it.
        QCOMPARE(net.run(sam, move(q.at(2), Placement::AfterCurrent)), CommandResult::Ok);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("b"), QStringLiteral("a"), QStringLiteral("c")}));
        QCOMPARE(net.run(sam, move(q.at(1), Placement::AfterCurrent)), CommandResult::Ok);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(net.run(sam, add(QStringLiteral("n"), Placement::AfterCurrent)), CommandResult::Ok);
        QCOMPARE(net.host.state().queue.at(1).song.songId, QStringLiteral("n"));
        QCOMPARE(net.host.state().queue.at(1).addedBy, QStringLiteral("Sam"));
        QCOMPARE(net.run(sam, command(CommandKind::SetShuffle)), CommandResult::Ok);
        QCOMPARE(net.run(sam, command(CommandKind::Clear)), CommandResult::Ok);
        QVERIFY(net.host.state().queue.isEmpty());
        QCOMPARE(net.host.state().currentItemId, quint64(0));
        QCOMPARE(net.run(sam, command(CommandKind::Next)), CommandResult::NothingToPlay);
        QCOMPARE(net.run(sam, command(CommandKind::Play)), CommandResult::NothingToPlay);
        QCOMPARE(sam.member.state(), net.host.state());
    }

    void playWinsInsideTheWindow()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.run(sam, add(QStringLiteral("a")));
        net.run(sam, command(CommandKind::Play));

        // Pause first, then play: playing wins.
        QCOMPARE(net.fire(sam, command(CommandKind::Pause)).result, CommandResult::Ok);
        QVERIFY(!net.host.state().playing);
        net.clock.advanceNs(100'000'000);
        QCOMPARE(net.fire(kim, command(CommandKind::Play)).result, CommandResult::Ok);
        QVERIFY(net.host.state().playing);

        // Play first, then pause: the pause is dropped.
        net.run(sam, command(CommandKind::Pause));
        net.clock.advanceNs(2 * transportDebounceNs);
        QCOMPARE(net.fire(sam, command(CommandKind::Play)).result, CommandResult::Ok);
        net.clock.advanceNs(100'000'000);
        const Outcome dropped = net.fire(kim, command(CommandKind::Pause));
        QCOMPARE(dropped.result, CommandResult::PlayWins);
        QCOMPARE(dropped.winner, QStringLiteral("Sam"));
        QVERIFY(net.host.state().playing);
        QCOMPARE(kim.member.state(), net.host.state());

        // After the window the last command wins.
        net.clock.advanceNs(transportDebounceNs);
        QCOMPARE(net.fire(kim, command(CommandKind::Pause)).result, CommandResult::Ok);
        QVERIFY(!net.host.state().playing);
    }

    void pauseAgainstPauseIsOk()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.run(sam, add(QStringLiteral("a")));
        net.run(sam, command(CommandKind::Play));
        QSignalSpy samSpy(&sam.member, &GroupSessionMember::commandFinished);
        QSignalSpy kimSpy(&kim.member, &GroupSessionMember::commandFinished);
        sam.member.sendCommand(command(CommandKind::Pause));
        kim.member.sendCommand(command(CommandKind::Pause));
        net.pump();
        QCOMPARE(samSpy.first().at(1).value<CommandResult>(), CommandResult::Ok);
        QCOMPARE(kimSpy.first().at(1).value<CommandResult>(), CommandResult::Ok);
        QVERIFY(!net.host.state().playing);
    }

    void staleNextIsDropped()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.run(sam, add(id));
        }
        net.run(sam, command(CommandKind::Play));
        const QList<quint64> items = ids(net.host.state());
        net.clock.advanceNs(2 * transportDebounceNs);

        // Both members press next on the first song. The first goes through. The second is dropped.
        QSignalSpy samSpy(&sam.member, &GroupSessionMember::commandFinished);
        QSignalSpy kimSpy(&kim.member, &GroupSessionMember::commandFinished);
        sam.member.sendCommand(command(CommandKind::Next));
        kim.member.sendCommand(command(CommandKind::Next));
        net.pump();
        QCOMPARE(samSpy.first().at(1).value<CommandResult>(), CommandResult::Ok);
        QVERIFY(samSpy.first().at(2).toString().isEmpty());
        QCOMPARE(kimSpy.first().at(1).value<CommandResult>(), CommandResult::Stale);
        QCOMPARE(kimSpy.first().at(2).toString(), QStringLiteral("Sam"));
        QCOMPARE(net.host.state().currentItemId, items.at(1));
        QCOMPARE(kim.member.state(), net.host.state());
    }

    void sameMemberCanSkipTwoSongs()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.run(sam, add(id));
        }
        net.run(sam, command(CommandKind::Play));
        const QList<quint64> items = ids(net.host.state());
        net.clock.advanceNs(2 * transportDebounceNs);
        QCOMPARE(net.fire(sam, command(CommandKind::Next)).result, CommandResult::Ok);
        QCOMPARE(net.fire(sam, command(CommandKind::Next)).result, CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, items.at(2));

        // A command of the same member is never checked, even when it carries an old item id.
        Command old = command(CommandKind::Previous);
        old.stateSeen = true;
        old.seenItemId = items.at(0);
        old.seenPlaying = true;
        QCOMPARE(net.fire(sam, old).result, CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, items.at(1));
    }

    void windowEndsAfterHalfASecond()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.run(sam, add(id));
        }
        net.run(sam, command(CommandKind::Play));
        const QList<quint64> items = ids(net.host.state());
        Command stale = command(CommandKind::Next);
        stale.stateSeen = true;
        stale.seenItemId = items.at(0);
        stale.seenPlaying = true;

        net.clock.advanceNs(2 * transportDebounceNs);
        QCOMPARE(net.fire(sam, command(CommandKind::Next)).result, CommandResult::Ok);
        net.clock.advanceNs(transportDebounceNs - 1);
        QCOMPARE(net.fire(kim, stale).result, CommandResult::Stale);
        QCOMPARE(net.host.state().currentItemId, items.at(1));
        // A dropped command does not move the window.
        net.clock.advanceNs(1);
        QCOMPARE(net.fire(kim, stale).result, CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, items.at(2));
    }

    void firstSeekWins()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.run(sam, add(QStringLiteral("a")));
        net.run(sam, command(CommandKind::Play));
        net.clock.advanceNs(2 * transportDebounceNs);

        QCOMPARE(net.fire(sam, seek(10'000'000'000)).result, CommandResult::Ok);
        net.clock.advanceNs(200'000'000);
        const Outcome dropped = net.fire(kim, seek(20'000'000'000));
        QCOMPARE(dropped.result, CommandResult::SeekTaken);
        QCOMPARE(dropped.winner, QStringLiteral("Sam"));
        QCOMPARE(net.host.state().positionNs, qint64(10'000'000'000));
        // The same member can seek again at once.
        QCOMPARE(net.fire(sam, seek(12'000'000'000)).result, CommandResult::Ok);

        net.clock.advanceNs(2 * transportDebounceNs);
        QCOMPARE(net.fire(kim, seek(20'000'000'000)).result, CommandResult::Ok);
        QCOMPARE(net.host.state().positionNs, qint64(20'000'000'000));
    }

    void hostCommandsAreStaleOnlyWithAnExpectation()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.run(sam, add(id));
        }
        net.run(sam, command(CommandKind::Play));
        const QList<quint64> items = ids(net.host.state());
        net.clock.advanceNs(2 * transportDebounceNs);
        QCOMPARE(net.fire(sam, command(CommandKind::Next)).result, CommandResult::Ok);

        // The host UI acts on its own state. It carries no expectation, so it is never stale.
        QString winner;
        QCOMPARE(net.host.applyCommand(hostMemberId, command(CommandKind::Next), &winner), CommandResult::Ok);
        QCOMPARE(net.host.state().currentItemId, items.at(2));
        QVERIFY(winner.isEmpty());

        // With an expectation the host follows the same rule as a member.
        net.run(sam, command(CommandKind::Play));
        QCOMPARE(net.fire(sam, command(CommandKind::Previous)).result, CommandResult::Ok);
        Command old = command(CommandKind::Next);
        old.stateSeen = true;
        old.seenItemId = items.at(2);
        old.seenPlaying = true;
        QCOMPARE(net.host.applyCommand(hostMemberId, old, &winner), CommandResult::Stale);
        QCOMPARE(winner, QStringLiteral("Sam"));
    }

    void conflictRulesDoNotChangeMode2()
    {
        Net net(GroupMode::HostControl);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        const Outcome denied = net.fire(sam, command(CommandKind::Pause));
        QCOMPARE(denied.result, CommandResult::NotAllowed);
        QVERIFY(denied.winner.isEmpty());

        // Only the host sends transport commands. It is the only sender, so no rule applies.
        net.host.applyCommand(hostMemberId, add(QStringLiteral("a")));
        net.host.applyCommand(hostMemberId, add(QStringLiteral("b")));
        QCOMPARE(net.host.applyCommand(hostMemberId, command(CommandKind::Play)), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, command(CommandKind::Next)), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, command(CommandKind::Pause)), CommandResult::Ok);
        QVERIFY(!net.host.state().playing);
        QCOMPARE(net.fire(sam, suggest(QStringLiteral("x"))).result, CommandResult::Ok);
    }

    void memberCannotChangeAnythingInMode2()
    {
        Net net(GroupMode::HostControl);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        QCOMPARE(net.host.applyCommand(hostMemberId, add(QStringLiteral("a"))), CommandResult::Ok);
        net.pump();
        const quint64 item = net.host.state().queue.first().itemId;
        const GroupState before = net.host.state();

        Command repeat = command(CommandKind::SetRepeat);
        repeat.repeat = RepeatMode::One;
        const QList<Command> refused = {add(QStringLiteral("b")),     withId(CommandKind::Remove, item),
                                        move(item, Placement::Front), command(CommandKind::Clear),
                                        withId(CommandKind::PlayItem, item),
                                        command(CommandKind::Play),   command(CommandKind::Pause),
                                        seek(1),                      command(CommandKind::Next),
                                        command(CommandKind::Previous), command(CommandKind::SetShuffle),
                                        repeat,                       setMode(GroupMode::Equal),
                                        accept(1, Placement::End),    withId(CommandKind::Reject, 1)};
        for (const Command &c : refused) {
            QCOMPARE(net.run(sam, c), CommandResult::NotAllowed);
        }
        QCOMPARE(net.host.state(), before);
        // The host can still do everything.
        QCOMPARE(net.host.applyCommand(hostMemberId, command(CommandKind::Play)), CommandResult::Ok);
        QVERIFY(net.host.state().playing);
    }

    void suggestionsAreAcceptedRejectedAndWithdrawn()
    {
        Net net(GroupMode::HostControl);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.host.applyCommand(hostMemberId, add(QStringLiteral("a")));
        net.host.applyCommand(hostMemberId, add(QStringLiteral("b")));
        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        net.pump();

        QSignalSpy hostSpy(&net.host, &GroupSessionHost::suggestionAdded);
        QCOMPARE(net.run(sam, suggest(QStringLiteral("s1"))), CommandResult::Ok);
        QCOMPARE(net.run(sam, suggest(QStringLiteral("s2"))), CommandResult::Ok);
        QCOMPARE(net.run(kim, suggest(QStringLiteral("k1"))), CommandResult::Ok);
        QCOMPARE(hostSpy.count(), 3);
        QCOMPARE(net.host.state().suggestions.size(), 3);
        QCOMPARE(net.host.state().suggestions.first().memberName, QStringLiteral("Sam"));
        QCOMPARE(kim.member.state().suggestions, net.host.state().suggestions);
        const QList<Suggestion> open = net.host.state().suggestions;

        // The host accepts one as the next song and one at the end.
        QSignalSpy samResolved(&sam.member, &GroupSessionMember::suggestionResolved);
        QSignalSpy kimResolved(&kim.member, &GroupSessionMember::suggestionResolved);
        QCOMPARE(net.host.applyCommand(hostMemberId, accept(open.at(0).suggestionId, Placement::AfterCurrent)), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, accept(open.at(2).suggestionId, Placement::End)), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, withId(CommandKind::Reject, open.at(1).suggestionId)), CommandResult::Ok);
        net.pump();
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("a"), QStringLiteral("s1"), QStringLiteral("b"), QStringLiteral("k1")}));
        QCOMPARE(net.host.state().queue.at(1).addedBy, QStringLiteral("Sam"));
        QCOMPARE(net.host.state().queue.at(3).addedBy, QStringLiteral("Kim"));
        QVERIFY(net.host.state().suggestions.isEmpty());
        // Only the owner hears the result.
        QCOMPARE(samResolved.count(), 2);
        QCOMPARE(samResolved.at(0).at(1).value<SuggestionEnd>(), SuggestionEnd::Accepted);
        QCOMPARE(samResolved.at(1).at(1).value<SuggestionEnd>(), SuggestionEnd::Rejected);
        QCOMPARE(kimResolved.count(), 1);
        QCOMPARE(sam.member.state(), net.host.state());
        QCOMPARE(kim.member.state(), net.host.state());

        // A suggestion that is gone gives a result. A wrong placement is invalid.
        QCOMPARE(net.host.applyCommand(hostMemberId, withId(CommandKind::Reject, open.at(1).suggestionId)), CommandResult::SuggestionGone);
        QCOMPARE(net.run(sam, suggest(QStringLiteral("s3"))), CommandResult::Ok);
        const quint64 s3 = net.host.state().suggestions.first().suggestionId;
        QCOMPARE(net.host.applyCommand(hostMemberId, accept(s3, Placement::Front)), CommandResult::Invalid);
        QCOMPARE(net.host.state().suggestions.size(), 1);

        // Only the owner withdraws. The owner does not get an event for its own withdrawal.
        samResolved.clear();
        QCOMPARE(net.run(kim, withId(CommandKind::Withdraw, s3)), CommandResult::NotOwner);
        QCOMPARE(net.host.applyCommand(hostMemberId, withId(CommandKind::Withdraw, s3)), CommandResult::NotOwner);
        QCOMPARE(net.host.state().suggestions.size(), 1);
        QCOMPARE(net.run(sam, withId(CommandKind::Withdraw, s3)), CommandResult::Ok);
        QVERIFY(net.host.state().suggestions.isEmpty());
        QVERIFY(kim.member.state().suggestions.isEmpty());
        QCOMPARE(samResolved.count(), 0);
        QCOMPARE(net.run(sam, withId(CommandKind::Withdraw, s3)), CommandResult::SuggestionGone);
    }

    void suggestionRulesAndLimits()
    {
        Net net(GroupMode::Equal);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        QCOMPARE(net.run(sam, suggest(QStringLiteral("x"))), CommandResult::WrongMode);
        net.host.applyCommand(hostMemberId, setMode(GroupMode::HostControl));
        net.pump();
        QCOMPARE(net.host.applyCommand(hostMemberId, suggest(QStringLiteral("x"))), CommandResult::NotAllowed);
        Command empty = suggest(QStringLiteral("x"));
        empty.song.songId.clear();
        QCOMPARE(net.run(sam, empty), CommandResult::Invalid);
        for (int i = 0; i < SessionLimits::maxSuggestionsPerMember; ++i) {
            QCOMPARE(net.run(sam, suggest(QString::number(i))), CommandResult::Ok);
        }
        QCOMPARE(net.run(sam, suggest(QStringLiteral("more"))), CommandResult::LimitReached);
    }

    void modeSwitchesMoveSuggestionsToTheQueue()
    {
        Net net(GroupMode::HostControl);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.host.applyCommand(hostMemberId, add(QStringLiteral("a")));
        net.run(sam, suggest(QStringLiteral("s1")));
        net.run(kim, suggest(QStringLiteral("k1")));
        net.run(sam, suggest(QStringLiteral("s2")));

        QSignalSpy samMode(&sam.member, &GroupSessionMember::modeChanged);
        QCOMPARE(net.host.applyCommand(hostMemberId, setMode(GroupMode::Equal)), CommandResult::Ok);
        net.pump();
        QCOMPARE(samMode.count(), 1);
        QCOMPARE(sam.member.state().mode, GroupMode::Equal);
        QCOMPARE(songs(net.host.state()), (QStringList{QStringLiteral("a"), QStringLiteral("s1"), QStringLiteral("k1"), QStringLiteral("s2")}));
        QCOMPARE(net.host.state().queue.at(1).addedBy, QStringLiteral("Sam"));
        QCOMPARE(net.host.state().queue.at(2).addedBy, QStringLiteral("Kim"));
        QCOMPARE(net.host.state().queue.at(3).addedBy, QStringLiteral("Sam"));
        QVERIFY(net.host.state().suggestions.isEmpty());
        QCOMPARE(sam.member.state(), net.host.state());
        QCOMPARE(kim.member.state(), net.host.state());
        // The same mode again changes nothing.
        const quint64 version = net.host.state().version;
        QCOMPARE(net.host.applyCommand(hostMemberId, setMode(GroupMode::Equal)), CommandResult::Ok);
        QCOMPARE(net.host.state().version, version);

        QCOMPARE(net.run(sam, add(QStringLiteral("z"))), CommandResult::Ok);
        QCOMPARE(net.host.applyCommand(hostMemberId, setMode(GroupMode::HostControl)), CommandResult::Ok);
        net.pump();
        QCOMPARE(kim.member.state().mode, GroupMode::HostControl);
        QCOMPARE(net.run(kim, add(QStringLiteral("y"))), CommandResult::NotAllowed);
        QCOMPARE(kim.member.state(), net.host.state());
    }

    void noticesGoToTheOtherMembersInMode1Only()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b")}) {
            net.run(sam, add(id));
        }
        QSignalSpy samSpy(&sam.member, &GroupSessionMember::notice);
        QSignalSpy kimSpy(&kim.member, &GroupSessionMember::notice);
        QSignalSpy hostSpy(&net.host, &GroupSessionHost::notice);

        net.run(sam, command(CommandKind::Next));
        net.run(sam, command(CommandKind::Next));
        net.run(sam, command(CommandKind::Previous));
        net.run(sam, seek(1000));
        net.run(sam, command(CommandKind::Pause));
        net.run(sam, command(CommandKind::Pause)); // no change, no notice
        net.run(sam, command(CommandKind::Play));
        net.run(sam, command(CommandKind::Clear));
        net.run(sam, command(CommandKind::Clear)); // empty, no notice
        const QList<NoticeAction> expected = {NoticeAction::Next, NoticeAction::Next, NoticeAction::Previous,
                                              NoticeAction::Seek, NoticeAction::Pause, NoticeAction::Resume, NoticeAction::Clear};
        QCOMPARE(kimSpy.count(), expected.size());
        QCOMPARE(hostSpy.count(), expected.size());
        QCOMPARE(samSpy.count(), 0);
        for (int i = 0; i < expected.size(); ++i) {
            const Notice n = kimSpy.at(i).at(0).value<Notice>();
            QCOMPARE(n.action, expected.at(i));
            QCOMPARE(n.memberName, QStringLiteral("Sam"));
        }

        // The host's own actions give no notice. A refused command gives none. Mode 2 gives none.
        kimSpy.clear();
        hostSpy.clear();
        net.host.applyCommand(hostMemberId, add(QStringLiteral("c")));
        net.host.applyCommand(hostMemberId, command(CommandKind::Next));
        net.host.applyCommand(hostMemberId, seek(1));
        net.host.applyCommand(hostMemberId, command(CommandKind::Pause));
        net.host.applyCommand(hostMemberId, setMode(GroupMode::HostControl));
        net.run(sam, command(CommandKind::Next));
        net.host.applyCommand(hostMemberId, command(CommandKind::Next));
        net.pump();
        QCOMPARE(kimSpy.count(), 0);
        QCOMPARE(hostSpy.count(), 0);
        QCOMPARE(samSpy.count(), 0);
    }

    void leavingMembersKeepTheirSuggestions()
    {
        Net net(GroupMode::HostControl);
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        QSignalSpy hostLeft(&net.host, &GroupSessionHost::memberLeft);
        QSignalSpy hostJoined(&net.host, &GroupSessionHost::memberJoined);
        QSignalSpy kimLeft(&kim.member, &GroupSessionMember::memberLeft);
        QSignalSpy kimJoined(&kim.member, &GroupSessionMember::memberJoined);
        net.run(sam, suggest(QStringLiteral("s1")));
        const quint32 samId = sam.id;
        net.leave(samId);
        QCOMPARE(hostLeft.count(), 1);
        QCOMPARE(hostLeft.first().first().toString(), QStringLiteral("Sam"));
        QCOMPARE(kimLeft.count(), 1);
        QCOMPARE(net.host.state().members.size(), 2);
        QCOMPARE(net.host.state().suggestions.size(), 1);
        QCOMPARE(net.host.state().suggestions.first().memberName, QStringLiteral("Sam"));
        QCOMPARE(kim.member.state(), net.host.state());
        // The host can still accept it. A member that is gone cannot withdraw.
        QCOMPARE(net.host.applyCommand(samId, withId(CommandKind::Withdraw, 1)), CommandResult::NotMember);
        QCOMPARE(net.host.applyCommand(hostMemberId, accept(1, Placement::End)), CommandResult::Ok);
        QCOMPARE(net.host.state().queue.first().addedBy, QStringLiteral("Sam"));

        net.join(QStringLiteral("Lee"));
        QCOMPARE(kimJoined.count(), 1);
        QCOMPARE(kimJoined.first().first().toString(), QStringLiteral("Lee"));
        QCOMPARE(hostJoined.count(), 1);
        // A connection that never sent hello is not a member.
        net.host.memberDisconnected(99);
        QCOMPARE(hostLeft.count(), 1);
    }

    void garbageAndSpoofingAreHandled()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        net.run(sam, add(QStringLiteral("a")));
        const GroupState before = net.host.state();

        for (const quint8 type : {quint8(MessageType::Hello), quint8(MessageType::Command), quint8(MessageType::Snapshot), quint8(99), quint8(0)}) {
            net.host.handleMessage(sam.id, type, QByteArray());
            net.host.handleMessage(sam.id, type, QByteArray(300, '\xff'));
            net.host.handleMessage(sam.id, type, QByteArray(2'000'000, 'x'));
            sam.member.handleMessage(type, QByteArray(300, '\xff'));
            sam.member.handleMessage(type, QByteArray(2'000'000, 'x'));
        }
        // A message with the id of the host is dropped, so a member cannot act as the host.
        net.host.handleMessage(hostMemberId, quint8(MessageType::Command), SessionWire::encode(SessionMessages::CommandMessage{1, setMode(GroupMode::HostControl)}));
        // A second hello does not change the name.
        net.host.handleMessage(sam.id, quint8(MessageType::Hello), SessionWire::encode(SessionMessages::Hello{QStringLiteral("Kim")}));
        net.pump();
        QCOMPARE(net.host.state(), before);
        QCOMPARE(sam.member.state(), before);

        // The owner of a suggestion is the transport id, not a field of the message.
        net.host.applyCommand(hostMemberId, setMode(GroupMode::HostControl));
        net.run(sam, suggest(QStringLiteral("s")));
        const quint64 id = net.host.state().suggestions.first().suggestionId;
        QCOMPARE(net.host.state().suggestions.first().memberId, sam.id);
        QCOMPARE(net.run(kim, withId(CommandKind::Withdraw, id)), CommandResult::NotOwner);

        // A command of a connection without hello is refused.
        const QByteArray payload = SessionWire::encode(SessionMessages::CommandMessage{1, command(CommandKind::Play)});
        QSignalSpy sent(&net.host, &GroupSessionHost::playbackChanged);
        net.host.handleMessage(77, quint8(MessageType::Command), payload);
        net.pump();
        QCOMPARE(sent.count(), 0);
        QCOMPARE(net.host.applyCommand(77, command(CommandKind::Play)), CommandResult::NotMember);
    }

    void aMemberAsksForANewSnapshotWhenAnUpdateIsMissing()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        Net::Peer &kim = net.join(QStringLiteral("Kim"));
        QSignalSpy desynced(&kim.member, &GroupSessionMember::desynced);

        net.dropType = quint8(MessageType::QueueInsert);
        net.run(sam, add(QStringLiteral("a")));
        net.dropType.reset();
        QVERIFY(kim.member.state().queue.isEmpty());
        // The next update has a version gap. The member asks and gets the full state.
        net.run(sam, add(QStringLiteral("b")));
        QCOMPARE(desynced.count(), 1);
        QCOMPARE(kim.member.state(), net.host.state());
        QCOMPARE(songs(kim.member.state()), (QStringList{QStringLiteral("a"), QStringLiteral("b")}));
        net.run(sam, add(QStringLiteral("c")));
        QCOMPARE(kim.member.state(), net.host.state());
        QCOMPARE(desynced.count(), 1);
    }

    void playbackFollowsTheRepeatAndShuffleModes()
    {
        Net net;
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.host.applyCommand(hostMemberId, add(id));
        }
        const QList<quint64> q = ids(net.host.state());
        QSignalSpy current(&net.host, &GroupSessionHost::currentItemChanged);
        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        QCOMPARE(net.host.state().currentItemId, q.at(0));

        net.host.trackFinished();
        QCOMPARE(net.host.state().currentItemId, q.at(1));
        net.host.trackFinished();
        net.host.trackFinished(); // end of the queue, repeat off: stop at the last item
        QCOMPARE(net.host.state().currentItemId, q.at(2));
        QVERIFY(!net.host.state().playing);

        Command repeat = command(CommandKind::SetRepeat);
        repeat.repeat = RepeatMode::All;
        net.host.applyCommand(hostMemberId, repeat);
        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        net.host.trackFinished();
        QCOMPARE(net.host.state().currentItemId, q.at(0));
        QVERIFY(net.host.state().playing);
        net.host.applyCommand(hostMemberId, command(CommandKind::Previous));
        QCOMPARE(net.host.state().currentItemId, q.at(2));

        repeat.repeat = RepeatMode::One;
        net.host.applyCommand(hostMemberId, repeat);
        net.host.trackFinished();
        QCOMPARE(net.host.state().currentItemId, q.at(2));

        // Shuffle chooses another item each time.
        net.host.applyCommand(hostMemberId, command(CommandKind::SetShuffle));
        Command shuffleOn = command(CommandKind::SetShuffle);
        shuffleOn.flag = true;
        net.host.applyCommand(hostMemberId, shuffleOn);
        repeat.repeat = RepeatMode::Off;
        net.host.applyCommand(hostMemberId, repeat);
        for (int i = 0; i < 50; ++i) {
            const quint64 before = net.host.state().currentItemId;
            net.host.applyCommand(hostMemberId, command(CommandKind::Next));
            QVERIFY(net.host.state().currentItemId != before);
        }

        // Removing the current item hands over to the next item and keeps the play state.
        net.host.applyCommand(hostMemberId, command(CommandKind::SetShuffle));
        net.host.applyCommand(hostMemberId, withId(CommandKind::PlayItem, q.at(1)));
        net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, q.at(1)));
        QCOMPARE(net.host.state().currentItemId, q.at(2));
        QVERIFY(net.host.state().playing);
        net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, q.at(2)));
        QCOMPARE(net.host.state().currentItemId, quint64(0));
        QVERIFY(!net.host.state().playing);
        QVERIFY(current.count() > 0);
    }

    void upcomingItemFollowsTheOrderAndTheRepeatModes()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.host.applyCommand(hostMemberId, add(id));
        }
        const QList<quint64> q = ids(net.host.state());
        QCOMPARE(net.host.state().upcomingItemId, quint64(0)); // nothing is current

        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        QCOMPARE(net.host.state().upcomingItemId, q.at(1));
        QVERIFY(!net.host.state().advanced);
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());

        // The end of an item starts the upcoming item and marks it as an advance.
        net.host.trackFinished();
        QCOMPARE(net.host.state().currentItemId, q.at(1));
        QCOMPARE(net.host.state().upcomingItemId, q.at(2));
        QVERIFY(net.host.state().advanced);
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());
        net.host.applyCommand(hostMemberId, command(CommandKind::Pause));
        QVERIFY(net.host.state().advanced); // the flag belongs to the current item
        net.host.applyCommand(hostMemberId, withId(CommandKind::PlayItem, q.at(1)));
        QVERIFY(!net.host.state().advanced);

        // The last item has no upcoming item with repeat off. Repeat all wraps. Repeat one names the item itself.
        net.host.applyCommand(hostMemberId, withId(CommandKind::PlayItem, q.at(2)));
        QCOMPARE(net.host.state().upcomingItemId, quint64(0));
        Command repeat = command(CommandKind::SetRepeat);
        repeat.repeat = RepeatMode::All;
        net.host.applyCommand(hostMemberId, repeat);
        QCOMPARE(net.host.state().upcomingItemId, q.at(0));
        repeat.repeat = RepeatMode::One;
        net.host.applyCommand(hostMemberId, repeat);
        QCOMPARE(net.host.state().upcomingItemId, q.at(2));
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());
    }

    void shuffleChoosesTheUpcomingItemAheadAndKeepsIt()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}) {
            net.host.applyCommand(hostMemberId, add(id));
        }
        Command shuffleOn = command(CommandKind::SetShuffle);
        shuffleOn.flag = true;
        net.host.applyCommand(hostMemberId, shuffleOn);
        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        for (int i = 0; i < 30; ++i) {
            const quint64 current = net.host.state().currentItemId;
            const quint64 upcoming = net.host.state().upcomingItemId;
            QVERIFY(upcoming != 0);
            QVERIFY(upcoming != current);
            QVERIFY(net.host.state().find(upcoming));
            // An unrelated change keeps the choice.
            net.host.applyCommand(hostMemberId, add(QStringLiteral("x"), Placement::End));
            net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, net.host.state().queue.last().itemId));
            QCOMPARE(net.host.state().upcomingItemId, upcoming);
            net.pump();
            QCOMPARE(sam.member.state().upcomingItemId, upcoming);
            net.host.trackFinished();
            QCOMPARE(net.host.state().currentItemId, upcoming);
        }

        // The upcoming item leaves the queue: the host chooses another item and tells the members.
        const quint64 upcoming = net.host.state().upcomingItemId;
        net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, upcoming));
        QVERIFY(net.host.state().upcomingItemId != upcoming);
        QVERIFY(net.host.state().upcomingItemId != net.host.state().currentItemId);
        QVERIFY(net.host.state().find(net.host.state().upcomingItemId));
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());
    }

    void queueEditsComputeTheUpcomingItemAgain()
    {
        Net net;
        Net::Peer &sam = net.join(QStringLiteral("Sam"));
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            net.host.applyCommand(hostMemberId, add(id));
        }
        const QList<quint64> q = ids(net.host.state());
        net.host.applyCommand(hostMemberId, command(CommandKind::Play));
        QCOMPARE(net.host.state().upcomingItemId, q.at(1));

        // Insert after the current item.
        net.host.applyCommand(hostMemberId, add(QStringLiteral("n"), Placement::AfterCurrent));
        const quint64 inserted = net.host.state().queue.at(1).itemId;
        QCOMPARE(net.host.state().upcomingItemId, inserted);
        // Move the upcoming item away.
        net.host.applyCommand(hostMemberId, move(inserted, Placement::End));
        QCOMPARE(net.host.state().upcomingItemId, q.at(1));
        // Remove the upcoming item.
        net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, q.at(1)));
        QCOMPARE(net.host.state().upcomingItemId, q.at(2));
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());
        // Remove the current item: the successor becomes current and the upcoming item follows it.
        net.host.applyCommand(hostMemberId, withId(CommandKind::Remove, q.at(0)));
        QCOMPARE(net.host.state().currentItemId, q.at(2));
        QCOMPARE(net.host.state().upcomingItemId, inserted);
        // Clear.
        net.host.applyCommand(hostMemberId, command(CommandKind::Clear));
        QCOMPARE(net.host.state().upcomingItemId, quint64(0));
        net.pump();
        QCOMPARE(sam.member.state(), net.host.state());
    }

    void sessionRunsOverTheRealTransport()
    {
        GroupHostTransport hostTransport{GroupHostTransport::Config{}};
        QVERIFY(hostTransport.listen(QHostAddress::LocalHost, 0));
        GroupSessionHost::Config hostConfig;
        hostConfig.mode = GroupMode::HostControl;
        hostConfig.hostName = QStringLiteral("Host");
        SessionHostLink hostLink(hostTransport, hostConfig);
        GroupSessionHost &host = hostLink.session();

        GroupGuestTransport samTransport{GroupGuestTransport::Config{}};
        GroupGuestTransport kimTransport{GroupGuestTransport::Config{}};
        SessionMemberLink samLink(samTransport, QStringLiteral("Sam"));
        SessionMemberLink kimLink(kimTransport, QStringLiteral("Sam"));
        GroupSessionMember &sam = samLink.session();
        GroupSessionMember &kim = kimLink.session();
        QSignalSpy samJoined(&sam, &GroupSessionMember::joined);
        QSignalSpy kimJoined(&kim, &GroupSessionMember::joined);
        samTransport.connectToHost(QStringLiteral("127.0.0.1"), hostTransport.port(), hostTransport.joinKey());
        QTRY_COMPARE_WITH_TIMEOUT(samJoined.count(), 1, 5000);
        kimTransport.connectToHost(QStringLiteral("127.0.0.1"), hostTransport.port(), hostTransport.joinKey());
        QTRY_COMPARE_WITH_TIMEOUT(kimJoined.count(), 1, 5000);
        QCOMPARE(sam.selfName(), QStringLiteral("Sam"));
        QCOMPARE(kim.selfName(), QStringLiteral("Sam 2"));
        QTRY_COMPARE_WITH_TIMEOUT(sam.state().members.size(), 3, 5000);

        // Mode 2: the member can only suggest. The host accepts.
        QSignalSpy samResult(&sam, &GroupSessionMember::commandFinished);
        sam.sendCommand(add(QStringLiteral("a")));
        QTRY_COMPARE_WITH_TIMEOUT(samResult.count(), 1, 5000);
        QCOMPARE(samResult.last().at(1).value<CommandResult>(), CommandResult::NotAllowed);
        sam.sendCommand(suggest(QStringLiteral("a")));
        QTRY_COMPARE_WITH_TIMEOUT(host.state().suggestions.size(), 1, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(kim.state().suggestions.size(), 1, 5000);
        QCOMPARE(host.applyCommand(hostMemberId, accept(host.state().suggestions.first().suggestionId, Placement::End)), CommandResult::Ok);
        QTRY_COMPARE_WITH_TIMEOUT(kim.state().queue.size(), 1, 5000);

        // Mode 1: the member plays. The other member gets the notice.
        QSignalSpy kimNotice(&kim, &GroupSessionMember::notice);
        host.applyCommand(hostMemberId, setMode(GroupMode::Equal));
        QTRY_COMPARE_WITH_TIMEOUT(sam.state().mode, GroupMode::Equal, 5000);
        sam.sendCommand(command(CommandKind::Play));
        QTRY_COMPARE_WITH_TIMEOUT(kimNotice.count(), 1, 5000);
        QCOMPARE(kimNotice.first().at(0).value<Notice>(), (Notice{QStringLiteral("Sam"), NoticeAction::Resume}));
        QVERIFY(host.state().playing);
        QTRY_COMPARE_WITH_TIMEOUT(kim.state(), host.state(), 5000);
        QCOMPARE(sam.state(), host.state());

        // A member that leaves is removed.
        kimTransport.disconnectFromHost();
        QTRY_COMPARE_WITH_TIMEOUT(host.state().members.size(), 2, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(sam.state(), host.state(), 5000);
    }
};

QTEST_MAIN(TestGroupSession)
#include "tst_groupsession.moc"
