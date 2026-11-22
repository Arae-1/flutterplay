// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the Rust object GroupPlayback (crate araeplay_desktop, module group_playback), at the level of the object: the properties
// follow the state of the core, the events of the core are the signals of the C++ class, and the contract of the object.
//
// This file is NOT the port of src/group/autotests/tst_groupplayback.cpp. The 28 cases of that file test the C++ class GroupPlayback, which
// is the group logic. The group logic is ported to the crate araeplay_group, where the cases have their own tests
// (crates/araeplay-group/tests/tst_groupplayback.rs), and the core wiring has core tests (group_sim). The object here is the view of
// that logic. The state and the events come from the hooks group_feed_* of testing.rs.
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "group/groupplayback.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <QCoreApplication>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

#include <string>

using namespace Araeplay;

namespace
{
using Role = Rust::GroupPlayback::GroupPlaybackRole;
using Mode = Rust::GroupPlayback::GroupPlaybackGroupMode;

void feedEvent(const char *kind, const QString &first = QString(), const QString &second = QString(), int number = 0)
{
    const std::string firstText = first.toStdString();
    const std::string secondText = second.toStdString();
    const bool known = Testing::group_feed_event(::rust::Str(kind), ::rust::Str(firstText), ::rust::Str(secondText), number);
    Q_ASSERT(known);
    Q_UNUSED(known)
    QCoreApplication::processEvents();
}

void feedState(int role, bool inGroup, int mode)
{
    Testing::group_feed_state(role, inGroup, mode);
    QCoreApplication::processEvents();
}
} // namespace

class TestGroupPlaybackRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void aNewObjectIsInNoGroup()
    {
        Rust::GroupPlayback group;
        QVERIFY(!group.inGroupValue());
        QVERIFY(!group.joiningValue());
        QVERIFY(group.availableValue());
        QVERIFY(!group.reconnectingValue());
        QCOMPARE(group.roleValue(), Role::None);
        QCOMPARE(group.memberCountValue(), 0);
        QCOMPARE(group.suggestionCountValue(), 0);
        QVERIFY(group.getMembers() != nullptr);
        QVERIFY(group.getQueue() != nullptr);
        QVERIFY(group.getSuggestions() != nullptr);
        QVERIFY(group.getBrowser() != nullptr);
        QCOMPARE(group.minLatencyOffsetMsValue(), -500);
        QCOMPARE(group.maxLatencyOffsetMsValue(), 500);
        QCOMPARE(group.getMembers()->parent(), &group);
    }

    void theStateOfTheCoreIsTheValueOfTheProperties()
    {
        Rust::GroupPlayback group;
        QSignalSpy inGroup(&group, &Rust::GroupPlayback::inGroupChanged);
        QSignalSpy role(&group, &Rust::GroupPlayback::roleChanged);
        QSignalSpy mode(&group, &Rust::GroupPlayback::modeChanged);
        QSignalSpy canControl(&group, &Rust::GroupPlayback::canControlChanged);
        feedState(1, true, 2);
        QVERIFY(group.inGroupValue());
        QCOMPARE(group.roleValue(), Role::Host);
        QCOMPARE(group.modeValue(), Mode::HostControl);
        QCOMPARE(inGroup.size(), 1);
        QCOMPARE(role.size(), 1);
        QCOMPARE(mode.size(), 1);
        QCOMPARE(canControl.size(), 0);
        // The same state again gives no signal.
        feedState(1, true, 2);
        QCOMPARE(inGroup.size(), 1);
        QCOMPARE(role.size(), 1);
        feedState(0, false, 1);
        QVERIFY(!group.inGroupValue());
        QCOMPARE(group.roleValue(), Role::None);
        QCOMPARE(inGroup.size(), 2);
    }

    void theFlagsAndTheTextsFollowTheState()
    {
        Rust::GroupPlayback group;
        QSignalSpy joining(&group, &Rust::GroupPlayback::joiningChanged);
        QSignalSpy playback(&group, &Rust::GroupPlayback::playbackStateChanged);
        QSignalSpy mute(&group, &Rust::GroupPlayback::muteChanged);
        Testing::group_feed_flags(true, true, false, false, true, 40, true, true, 2, "Room", "AbC123");
        QCoreApplication::processEvents();
        QVERIFY(group.joiningValue());
        QVERIFY(group.reconnectingValue());
        QVERIFY(!group.availableValue());
        QVERIFY(!group.canControlValue());
        QVERIFY(group.muteValue());
        QCOMPARE(group.latencyOffsetMsValue(), 40);
        QVERIFY(group.otherServerSuspectedValue());
        QVERIFY(group.shuffleValue());
        QCOMPARE(group.repeatValue(), Rust::GroupPlayback::GroupPlaybackRepeatMode::One);
        QCOMPARE(group.groupNameValue(), QStringLiteral("Room"));
        QCOMPARE(group.joinKeyValue(), QStringLiteral("AbC123"));
        QCOMPARE(joining.size(), 1);
        QCOMPARE(mute.size(), 1);
        // The switch and the repeat mode share one signal.
        QCOMPARE(playback.size(), 1);
    }

    void theSetterOfTheOffsetClampsAndTellsTheChange()
    {
        Rust::GroupPlayback group;
        QSignalSpy offset(&group, &Rust::GroupPlayback::latencyOffsetMsChanged);
        group.setLatencyOffsetMs(900);
        QCOMPARE(group.latencyOffsetMsValue(), 500);
        group.setLatencyOffsetMs(-900);
        QCOMPARE(group.latencyOffsetMsValue(), -500);
        group.setLatencyOffsetMs(-500);
        QCOMPARE(offset.size(), 2);
        QSignalSpy mute(&group, &Rust::GroupPlayback::muteChanged);
        group.setMute(true);
        group.setMute(true);
        QVERIFY(group.muteValue());
        QCOMPARE(mute.size(), 1);
    }

    void membersAreJoinedAndLeft()
    {
        Rust::GroupPlayback group;
        QSignalSpy joined(&group, &Rust::GroupPlayback::memberJoined);
        QSignalSpy left(&group, &Rust::GroupPlayback::memberLeft);
        feedEvent("memberJoined", QStringLiteral("Sam"));
        feedEvent("memberLeft", QStringLiteral("Kim"));
        QCOMPARE(joined.size(), 1);
        QCOMPARE(joined.first().at(0).toString(), QStringLiteral("Sam"));
        QCOMPARE(left.size(), 1);
        QCOMPARE(left.first().at(0).toString(), QStringLiteral("Kim"));
    }

    void theEventsHaveTheirValues()
    {
        qRegisterMetaType<Notice>();
        qRegisterMetaType<Suggestion>();
        qRegisterMetaType<SuggestionEnd>();
        qRegisterMetaType<CommandResult>();
        qRegisterMetaType<GroupGuestTransport::Error>();
        Rust::GroupPlayback group;
        QSignalSpy notice(&group, &Rust::GroupPlayback::notice);
        QSignalSpy added(&group, &Rust::GroupPlayback::suggestionAdded);
        QSignalSpy resolved(&group, &Rust::GroupPlayback::suggestionResolved);
        QSignalSpy refused(&group, &Rust::GroupPlayback::commandRefused);
        QSignalSpy skipped(&group, &Rust::GroupPlayback::songSkippedLocally);
        QSignalSpy ended(&group, &Rust::GroupPlayback::sessionEnded);
        QSignalSpy failed(&group, &Rust::GroupPlayback::joinFailed);
        QSignalSpy suggested(&group, &Rust::GroupPlayback::suggested);
        QSignalSpy unavailable(&group, &Rust::GroupPlayback::unavailable);
        QSignalSpy reconnected(&group, &Rust::GroupPlayback::reconnected);

        feedEvent("notice", QStringLiteral("Sam"), QString(), 4);
        QCOMPARE(notice.size(), 1);
        const Notice noticeValue = notice.first().at(0).value<Notice>();
        QCOMPARE(noticeValue.memberName, QStringLiteral("Sam"));
        QVERIFY(noticeValue.action == NoticeAction::Pause);

        feedEvent("suggestionAdded", QStringLiteral("Sam"), QStringLiteral("Blue"));
        QCOMPARE(added.size(), 1);
        const Suggestion suggestionValue = added.first().at(0).value<Suggestion>();
        QCOMPARE(suggestionValue.memberName, QStringLiteral("Sam"));
        QCOMPARE(suggestionValue.song.title, QStringLiteral("Blue"));
        QCOMPARE(suggestionValue.song.songId, QStringLiteral("s1"));

        feedEvent("suggestionResolved", QStringLiteral("Sam"), QStringLiteral("Blue"), 1);
        QCOMPARE(resolved.size(), 1);
        QVERIFY(resolved.first().at(1).value<SuggestionEnd>() == SuggestionEnd::Accepted);

        feedEvent("commandRefused", QStringLiteral("Sam"), QString(), 10);
        QCOMPARE(refused.size(), 1);
        QVERIFY(refused.first().at(0).value<CommandResult>() == CommandResult::Stale);
        QCOMPARE(refused.first().at(1).toString(), QStringLiteral("Sam"));

        feedEvent("songSkipped", QStringLiteral("s1"), QStringLiteral("Blue"));
        QCOMPARE(skipped.size(), 1);
        QCOMPARE(skipped.first().at(0).toString(), QStringLiteral("s1"));
        QCOMPARE(skipped.first().at(1).toString(), QStringLiteral("Blue"));

        feedEvent("sessionEnded", QString(), QString(), 3);
        QCOMPARE(ended.size(), 1);
        QVERIFY(ended.first().at(0).value<GroupGuestTransport::Error>() == GroupGuestTransport::Error::Kicked);
        feedEvent("joinFailed", QString(), QString(), 1);
        QCOMPARE(failed.size(), 1);
        QVERIFY(failed.first().at(0).value<GroupGuestTransport::Error>() == GroupGuestTransport::Error::WrongKey);

        feedEvent("suggested", QString(), QString(), 2);
        QCOMPARE(suggested.first().at(0).toInt(), 2);
        feedEvent("unavailable");
        QCOMPARE(unavailable.size(), 1);
        feedEvent("reconnected");
        QCOMPARE(reconnected.size(), 1);
    }

    void aDeviceInAGroupCannotHostAnother()
    {
        Rust::GroupPlayback group;
        QSignalSpy unavailable(&group, &Rust::GroupPlayback::unavailable);
        feedState(2, true, 1);
        QVERIFY(!group.host(QStringLiteral("Room"), QStringLiteral("Me"), Mode::Equal));
        QVERIFY(!group.host(QStringLiteral("Room"), QStringLiteral("Me"), Mode::Equal, 4000));
        QCOMPARE(unavailable.size(), 0);
        // Outside of a group, and with the group available, the object sends the command to the core.
        feedState(0, false, 1);
        QVERIFY(group.host(QStringLiteral("Room"), QStringLiteral("Me"), Mode::HostControl));
        QVERIFY(group.startBrowsing());
    }

    void aJoinKeyHasSixLettersOrDigits()
    {
        Rust::GroupPlayback group;
        QVERIFY(group.isValidJoinKey(QStringLiteral("AbC123")));
        QVERIFY(!group.isValidJoinKey(QStringLiteral("AbC12")));
        QVERIFY(!group.isValidJoinKey(QStringLiteral("AbC12!")));
        QVERIFY(group.suggestsOtherServer(1, 3));
        QVERIFY(!group.suggestsOtherServer(2, 3));
    }

    /// The Rust object has the contract of the C++ class (GroupPlayback.json), except the members of the file GroupPlayback.rust-omit.json.
    void theContractOfGroupPlaybackStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/GroupPlayback.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "GroupPlayback.json");
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        QFile omitFile(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/GroupPlayback.rust-omit.json"));
        QVERIFY2(omitFile.open(QIODevice::ReadOnly), "GroupPlayback.rust-omit.json");
        const QJsonObject delta = QJsonDocument::fromJson(omitFile.readAll()).object();

        const QJsonObject actual = Testing::dumpContract(Rust::GroupPlayback::staticMetaObject, &GroupPlaybackEnums::staticMetaObject);
        QJsonObject cppPart;
        QJsonObject rustPart;
        const QString problem = Testing::checkRustDelta(golden, actual, delta, &cppPart, &rustPart);
        QVERIFY2(problem.isEmpty(), qPrintable(problem));
        // The registration (the "qml" key) is compared in tst_qmlcontract.
        cppPart.remove(QStringLiteral("qml"));
        rustPart.remove(QStringLiteral("qml"));
        // The order of the properties is the order of the declaration, which differs in Rust. The contract is the set.
        for (QJsonObject *part : {&cppPart, &rustPart}) {
            const QJsonArray properties = part->value(QStringLiteral("properties")).toArray();
            part->insert(QStringLiteral("properties"), Testing::sortedByName(properties));
        }
        QCOMPARE(QString::fromUtf8(QJsonDocument(rustPart).toJson()).split(QLatin1Char('\n')),
                 QString::fromUtf8(QJsonDocument(cppPart).toJson()).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestGroupPlaybackRs)
#include "tst_groupplayback_rs.moc"
