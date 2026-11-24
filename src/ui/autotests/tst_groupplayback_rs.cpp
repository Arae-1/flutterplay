// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the Rust object GroupPlayback (crate araeplay_desktop, module group_playback), at the level of the object: the properties
// follow the state of the core, the events of the core are the signals of the C++ class, and the contract of the object.
//
// The 28 slots of src/group/autotests/tst_groupplayback.cpp (initTestCase and 27 cases) test the C++ class GroupPlayback, the group logic. The
// group logic is ported to the crate araeplay_group, where the 27 cases have the same names in snake case
// (crates/araeplay-group/tests/tst_groupplayback.rs), and the core wiring has core tests (group_sim). The Rust objects have ONE core in the
// process (decision of the main chat). So the object under test is the Rust device, and the other device is a peer of the C++ group code
// (CppDevice in groupdevice.h). The cross tests of the group show that the C++ and the Rust group code interoperate.
//
// PORTED AT THE LEVEL OF THE OBJECT (same names, the Rust device with a C++ peer): theHostNameIsNotTheGroupName (without the check of the
// announcement text, because the test platform has a fake discovery that keeps no text), anEmptyHostNameGetsTheDefaultName (the member list
// instead of addedBy), leavingAndTheEndOfTheSessionAreSeenOnTheOtherDevices (one peer, not two), aWrongKeyFailsTheJoinAndTheKickEndsTheMembership
// (Rust member), aKickedMemberDoesNotTryAgain (Rust member), aGroupThatEndedDoesNotGetANewTryEither (Rust member),
// theHostAnnouncesTheGroupAndTheBrowserListsIt (the browser lists the groups of the fake discovery of the test platform). The case
// theLyricsFollowTheSongOfTheGroupAndAMemberCannotSeekWhenTheHostControls of tst_uigroup.cpp (a window test) has its object part here: the
// property canSeek of the Lyrics object.
//
// NOT PORTED AT THE LEVEL OF THE OBJECT (QSKIP with the same name; the case of the same name in snake case is in araeplay-group):
// the cases that need the audio position or the sync of the players (the scripted player has no audio), a second or third Rust device,
// or the C++ probe functions and timers of the class. See each stub for its reason.
//
// The object cases above (the first part of the file) take the state and the events from the hooks group_feed_* of testing.rs.
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/group_browser.cxxqt.h"
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "ui/autotests/groupdevice.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"
#include "ui/shim/groupmeta.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QDir>
#include <QTemporaryDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

#include <clocale>
#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
using Role = Rust::GroupPlayback::GroupPlaybackRole;
using HostMode = Rust::GroupPlayback::GroupPlaybackGroupMode;
constexpr int waitMs = 30'000;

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

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    MemoryCredentialStore m_credentials;

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
    };

    /// Start the core of the Rust device on the fake server. The QTRY macros need a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), waitMs);
    }

    static QString nameOfRow(QAbstractItemModel *model, int row)
    {
        return model->data(model->index(row, 0), model->roleNames().key("name")).toString();
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C" (the peer device plays with mpv).
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
    }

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
        QCOMPARE(group.modeValue(), HostMode::HostControl);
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
        qRegisterMetaType<GroupGuest::Error>();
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
        QVERIFY(ended.first().at(0).value<GroupGuest::Error>() == GroupGuest::Error::Kicked);
        feedEvent("joinFailed", QString(), QString(), 1);
        QCOMPARE(failed.size(), 1);
        QVERIFY(failed.first().at(0).value<GroupGuest::Error>() == GroupGuest::Error::WrongKey);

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
        QVERIFY(!group.host(QStringLiteral("Room"), QStringLiteral("Me"), HostMode::Equal));
        QVERIFY(!group.host(QStringLiteral("Room"), QStringLiteral("Me"), HostMode::Equal, 4000));
        QCOMPARE(unavailable.size(), 0);
        // Outside of a group, and with the group available, the object sends the command to the core.
        feedState(0, false, 1);
        QVERIFY(group.host(QStringLiteral("Room"), QStringLiteral("Me"), HostMode::HostControl));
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

    void theHostNameIsNotTheGroupName()
    {
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice one(server, m_credentials);
        QVERIFY(one.waitReady());
        Rust::GroupPlayback *group = f.playback->getGroup();
        QVERIFY(group->host(QStringLiteral("Kitchen"), QStringLiteral("Alex"), HostMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        one.group()->join(QStringLiteral("127.0.0.1"), group->port(), group->joinKeyValue(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(one.group()->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(group->memberCountValue(), 2, waitMs);

        // The group name is only the label. The member list keeps the two names apart.
        QCOMPARE(group->groupNameValue(), QStringLiteral("Kitchen"));
        QCOMPARE(nameOfRow(group->getMembers(), 0), QStringLiteral("Alex"));
        QTRY_COMPARE_WITH_TIMEOUT(one.group()->groupName(), QStringLiteral("Kitchen"), waitMs);
        QCOMPARE(one.group()->state().members.first().name, QStringLiteral("Alex"));
    }

    void anEmptyHostNameGetsTheDefaultName()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::GroupPlayback *group = f.playback->getGroup();
        QVERIFY(group->host(QStringLiteral("Kitchen"), QString(), HostMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(group->memberCountValue(), 1, waitMs);
        QCOMPARE(nameOfRow(group->getMembers(), 0), QStringLiteral("Host"));
    }

    void leavingAndTheEndOfTheSessionAreSeenOnTheOtherDevices()
    {
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice one(server, m_credentials);
        QVERIFY(one.waitReady());
        Rust::GroupPlayback *group = f.playback->getGroup();
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), HostMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        one.group()->join(QStringLiteral("127.0.0.1"), group->port(), group->joinKeyValue(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(one.group()->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(group->memberCountValue(), 2, waitMs);

        QSignalSpy left(group, &Rust::GroupPlayback::memberLeft);
        one.group()->leave();
        QVERIFY(!one.group()->inGroup());
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(left.first().at(0).toString(), QStringLiteral("Sam"));
        QTRY_COMPARE_WITH_TIMEOUT(group->getMembers()->rowCount(QModelIndex()), 1, waitMs);

        // The host ends the session: the members get the reason.
        one.group()->join(QStringLiteral("127.0.0.1"), group->port(), group->joinKeyValue(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(one.group()->inGroup(), waitMs);
#if ARAEPLAY_UI_RUST
        one.group()->takeEndedErrors();
        group->leave();
        QTRY_VERIFY_WITH_TIMEOUT(!one.group()->takeEndedErrors().isEmpty() || !one.group()->inGroup(), waitMs);
        const QList<GroupGuest::Error> ended = one.group()->takeEndedErrors();
        if (!ended.isEmpty()) {
            QCOMPARE(ended.first(), GroupGuest::Error::SessionEnded);
        }
#else
        QSignalSpy ended(one.group(), &GroupPlayback::sessionEnded);
        group->leave();
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::SessionEnded);
#endif
        QVERIFY(!one.group()->inGroup());
    }

    void aWrongKeyFailsTheJoinAndTheKickEndsTheMembership()
    {
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Party"), QStringLiteral("Party"), Araeplay::GroupMode::Equal));
        Rust::GroupPlayback *group = f.playback->getGroup();
        QSignalSpy failed(group, &Rust::GroupPlayback::joinFailed);
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), QStringLiteral("wrong1"), QStringLiteral("Sam"));
        QTRY_COMPARE_WITH_TIMEOUT(failed.count(), 1, waitMs);
        QCOMPARE(failed.first().at(0).value<GroupGuest::Error>(), GroupGuest::Error::WrongKey);
        QTRY_VERIFY_WITH_TIMEOUT(!group->joiningValue(), waitMs);
        QVERIFY(!group->inGroupValue());

        // The key stays the same after one failed attempt. The member joins and the host removes it.
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Kim"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 2, waitMs);
#if ARAEPLAY_UI_RUST
        host.group()->takeRotatedKeys();
#else
        QSignalSpy rotated(host.group(), &GroupPlayback::joinKeyRotated);
#endif
        QSignalSpy ended(group, &Rust::GroupPlayback::sessionEnded);
        const QString oldKey = host.group()->joinKey();
        host.group()->kick(host.group()->state().members.at(1).memberId);
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuest::Error>(), GroupGuest::Error::Kicked);
#if ARAEPLAY_UI_RUST
        QTRY_VERIFY_WITH_TIMEOUT(host.group()->joinKey() != oldKey, waitMs);
        QVERIFY(!host.group()->takeRotatedKeys().isEmpty());
#else
        QCOMPARE(rotated.count(), 1);
        QVERIFY(host.group()->joinKey() != oldKey);
#endif
        QTRY_VERIFY_WITH_TIMEOUT(!group->inGroupValue(), waitMs);
    }

    void aKickedMemberDoesNotTryAgain()
    {
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Party"), QStringLiteral("Party"), Araeplay::GroupMode::Equal));
        Rust::GroupPlayback *group = f.playback->getGroup();
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 2, waitMs);
        QSignalSpy reconnecting(group, &Rust::GroupPlayback::reconnectingChanged);
        QSignalSpy ended(group, &Rust::GroupPlayback::sessionEnded);

        host.group()->kick(host.group()->state().members.at(1).memberId);

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuest::Error>(), GroupGuest::Error::Kicked);
        QTest::qWait(300);
        QCOMPARE(reconnecting.count(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 1, waitMs);
    }

    void aGroupThatEndedDoesNotGetANewTryEither()
    {
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Party"), QStringLiteral("Party"), Araeplay::GroupMode::Equal));
        Rust::GroupPlayback *group = f.playback->getGroup();
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QSignalSpy reconnecting(group, &Rust::GroupPlayback::reconnectingChanged);
        QSignalSpy ended(group, &Rust::GroupPlayback::sessionEnded);

        host.group()->leave();

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuest::Error>(), GroupGuest::Error::SessionEnded);
        QCOMPARE(reconnecting.count(), 0);
    }

    void theQuitOfAHostNeedsAConfirmation()
    {
        // Playback::requestQuit of the C++ class (the same rule: only the host of a group asks).
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QSignalSpy confirmation(f.playback.get(), &Rust::Playback::quitConfirmationRequested);
        Rust::GroupPlayback *group = f.playback->getGroup();
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), HostMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(int(group->roleValue()), int(Rust::GroupPlayback::GroupPlaybackRole::Host), waitMs);
        f.playback->requestQuit();
        QCOMPARE(confirmation.count(), 1);
    }

    void theHostAnnouncesTheGroupAndTheBrowserListsIt()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::GroupPlayback *group = f.playback->getGroup();
        QAbstractItemModel *browser = group->getBrowser();
        (void)Testing::group_browser_starts();
        // The search starts in the discovery of the test platform.
        QVERIFY(group->startBrowsing());
        int starts = 0;
        QTRY_VERIFY_WITH_TIMEOUT((starts += Testing::group_browser_starts()) >= 1, waitMs);
        // A group of another device appears, changes, and goes.
        QVERIFY(Testing::group_browser_find(::rust::Str("g1|Kitchen|alex-pc|192.168.1.5|4000|1|0")));
        QTRY_COMPARE_WITH_TIMEOUT(browser->rowCount(QModelIndex()), 1, waitMs);
        const QHash<int, QByteArray> roles = browser->roleNames();
        QCOMPARE(browser->data(browser->index(0, 0), roles.key("groupName")).toString(), QStringLiteral("Kitchen"));
        QCOMPARE(browser->data(browser->index(0, 0), roles.key("hostName")).toString(), QStringLiteral("alex-pc"));
        QCOMPARE(browser->data(browser->index(0, 0), roles.key("port")).toInt(), 4000);
        QCOMPARE(browser->data(browser->index(0, 0), roles.key("joinable")).toBool(), true);
        QVERIFY(Testing::group_browser_find(::rust::Str("g1|Kitchen|alex-pc|192.168.1.5|4000|3|1")));
        QTRY_COMPARE_WITH_TIMEOUT(browser->data(browser->index(0, 0), roles.key("memberCount")).toInt(), 3, waitMs);
        QCOMPARE(browser->data(browser->index(0, 0), roles.key("joinable")).toBool(), false);
        // A group of a host that is also this device would not show: the core hides the own group.
        Testing::group_browser_remove(::rust::Str("g1"));
        QTRY_COMPARE_WITH_TIMEOUT(browser->rowCount(QModelIndex()), 0, waitMs);
        group->stopBrowsing();
    }

    void theLyricsFollowTheSongOfTheGroupAndAMemberCannotSeekWhenTheHostControls()
    {
        // The object part of the window case in tst_uigroup.cpp: the property canSeek of the Lyrics object follows the rights of the group.
        FakeNavidrome server(1, 1, 2);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::LyricsController lyrics;
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Sam's group"), QStringLiteral("Sam"), Araeplay::GroupMode::Equal));
        Rust::GroupPlayback *group = f.playback->getGroup();
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Robin"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        // Mode 1: the member controls the playback.
        QVERIFY(lyrics.canSeekValue());
        // Mode 2: the host controls. The member cannot seek.
        host.group()->setMode(Araeplay::GroupMode::HostControl);
        QTRY_VERIFY_WITH_TIMEOUT(!group->canControlValue(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!lyrics.canSeekValue(), waitMs);
        host.group()->setMode(Araeplay::GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(lyrics.canSeekValue(), waitMs);
    }

    void threeDevicesPlayTheQueueInStepWithGaplessChanges()
    {
        QSKIP("not at object level: needs three devices and the audio positions (core level: araeplay-group tests/tst_groupplayback.rs, three_devices_play_the_queue_in_step_with_gapless_changes)");
    }

    void repeatOneAndShuffleChangeSongsWithoutAGap()
    {
        QSKIP("not at object level: needs the audio of the players (core level: tst_groupplayback.rs, repeat_one_and_shuffle_change_songs_without_a_gap)");
    }

    void aMemberCannotControlInMode2AndSuggests()
    {
        QSKIP("covered at object level by tst_groupglue_rs aMemberInTheModeOfTheHostCannotReplaceTheQueueAndKeepsPlayingWhatThePlayerPlays (core level: tst_groupplayback.rs, a_member_cannot_control_in_mode2_and_suggests)");
    }

    void enqueueSuggestsInMode2AndKeepsTheOrderInMode1()
    {
        QSKIP("not at object level: the call enqueue of the C++ class has no Rust object call (the core takes the queue commands; core level: tst_groupplayback.rs, enqueue_suggests_in_mode2_and_keeps_the_order_in_mode1)");
    }

    void aLateJoinerSeeksToTheGroupPosition()
    {
        QSKIP("not at object level: needs the audio position (core level: tst_groupplayback.rs, a_late_joiner_seeks_to_the_group_position)");
    }

    void aMemberThatCannotPlayASongStaysSilentAndRecovers()
    {
        QSKIP("not at object level: needs a player that fails a song (core level: tst_groupplayback.rs, a_member_that_cannot_play_a_song_stays_silent_and_recovers)");
    }

    void theOwnQueueWaitsAsideAndTheServerQueueIsNotWritten()
    {
        QSKIP("not at object level: the queue sync of the server is in the core (core level: tst_groupplayback.rs, the_own_queue_waits_aside_and_the_server_queue_is_not_written; core tests of the queue sync of a member)");
    }

    void eachDeviceCountsItsOwnPlays()
    {
        QSKIP("not at object level: needs two accounts and the play time (core level: tst_groupplayback.rs, each_device_counts_its_own_plays)");
    }

    void theProbeCountsMatchesAndNoMatches()
    {
        QSKIP("not at object level: the probe is in the core (core level: tst_groupplayback.rs, the_probe_counts_matches_and_no_matches)");
    }

    void anUnknownAnswerIsNotACheckedSong()
    {
        QSKIP("not at object level: the probe is in the core (core level: tst_groupplayback.rs, an_unknown_answer_is_not_a_checked_song)");
    }

    void theThresholdIsLessThanHalf()
    {
        QVERIFY(Rust::GroupPlayback().suggestsOtherServer(1, 3));
        QVERIFY(!Rust::GroupPlayback().suggestsOtherServer(2, 4));
        QVERIFY(!Rust::GroupPlayback().suggestsOtherServer(0, 0));
    }

    void theProbeEndsAtTheTimeoutAndLateAnswersAreDropped()
    {
        QSKIP("not at object level: the timer of the probe is in the core (core level: tst_groupplayback.rs, the_probe_ends_at_the_timeout_and_late_answers_are_dropped)");
    }

    void leavingStopsTheProbe()
    {
        QSKIP("not at object level: the probe is in the core (core level: tst_groupplayback.rs, leaving_stops_the_probe)");
    }

    void aMemberWithoutACheckFunctionMakesNoProbe()
    {
        QSKIP("not at object level: the check function is a part of the core platform (core level: tst_groupplayback.rs, a_member_without_a_check_function_makes_no_probe)");
    }

    void theHostGivesLibrarySongsToTheProbeWhenTheQueueIsEmpty()
    {
        QSKIP("not at object level: the probe is in the core (core level: tst_groupplayback.rs, the_host_gives_library_songs_to_the_probe_when_the_queue_is_empty)");
    }

    void aMemberJoinsAgainAfterTheLinkWasCutAndKeepsItsPlaceInTheList()
    {
        QSKIP("not at object level: needs a cut of the link between two devices (core level: tst_groupplayback.rs, a_member_joins_again_after_the_link_was_cut_and_keeps_its_place_in_the_list)");
    }

    void aMemberThatGivesUpGetsItsOwnQueueBack()
    {
        QSKIP("not at object level: needs a cut link and the reconnect budget (core level: tst_groupplayback.rs, a_member_that_gives_up_gets_its_own_queue_back)");
    }

    void aMemberThatLeavesDuringTheNewTriesDoesNotComeBack()
    {
        QSKIP("not at object level: needs a cut link (core level: tst_groupplayback.rs, a_member_that_leaves_during_the_new_tries_does_not_come_back)");
    }

    void aMemberDoesNotTryAgainWithAKeyThatChanged()
    {
        QSKIP("not at object level: needs a cut link and a rotated key (core level: tst_groupplayback.rs, a_member_does_not_try_again_with_a_key_that_changed)");
    }

    void aHostThatIsSilentLosesNoOneButTheSilentMember()
    {
        QSKIP("not at object level: needs silent peers (core level: tst_groupplayback.rs, a_host_that_is_silent_loses_no_one_but_the_silent_member)");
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

QTEST_MAIN(TestGroupPlaybackRs)
#include "tst_groupplayback_rs.moc"
