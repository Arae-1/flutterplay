// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_groupnotifier.cpp to the Rust object GroupNotifier (crate flutterplay_desktop, module group_notifier).
// The case names are the names of tst_groupnotifier.cpp. The C++ test emits the signals of GroupPlayback. The Rust object takes the
// updates of the core, so the test sends the same events with the hooks group_feed_event and group_feed_state of testing.rs.
//
// DIFFERENCES FROM tst_groupnotifier.cpp:
//  - The group of the C++ test is a real GroupPlayback. The Rust object is not in a real group here: the case that needs the role of the
//    host (theSuggestionTextsAndTheRoles) and the mode (aModeChangeOutsideOfAGroupGivesNothing) send the state of the group with
//    group_feed_state. The group rules of the core have their own tests in the core.
//  - The option "Notify about group events" is not in AppSettings yet (S11). The test sets it with setNotifyGroupEvents.
//  - The window state is the C++ interface WindowState, as in the C++ test (FakeWindowState).
//  - The Rust object takes an update in the next turn of the event loop, so each feed runs the event loop once.
#include "flutterplay_desktop/src/group_notifier.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"
#include "ui/autotests/fakenotificationsender.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;
using Kind = NotificationSender::Kind;

namespace
{
constexpr int kInterval = 60;

/// The numbers of the group enums, as the hooks take them.
constexpr int roleHost = 1;
constexpr int modeEqual = 1;
constexpr int modeHostControl = 2;
constexpr int resultNotAllowed = 1;
constexpr int resultStale = 10;
constexpr int errorWrongKey = 1;
constexpr int errorKicked = 3;
constexpr int errorSessionEnded = 4;
constexpr int errorConnectionLost = 5;
constexpr int endAccepted = 1;
constexpr int endRejected = 2;
constexpr int endWithdrawn = 3;

/// Send an event of the group and run the event loop once, so that the object has handled it.
void feedEvent(const char *kind, const QString &first = QString(), const QString &second = QString(), int number = 0)
{
    const std::string firstText = first.toStdString();
    const std::string secondText = second.toStdString();
    const bool known = group_feed_event(::rust::Str(kind), ::rust::Str(firstText), ::rust::Str(secondText), number);
    Q_ASSERT(known);
    Q_UNUSED(known)
    QCoreApplication::processEvents();
}

void feedState(int role, bool inGroup, int mode)
{
    group_feed_state(role, inGroup, mode);
    QCoreApplication::processEvents();
}
} // namespace

class TestGroupNotifierRs : public QObject
{
    Q_OBJECT

private:
    struct Fixture {
        Fixture()
        {
            notifier.setSender(&sender);
            notifier.setWindowState(&window);
            notifier.setInterval(kInterval);
            QObject::connect(&notifier, &Rust::GroupNotifier::message, &notifier, [this](const QString &text) {
                messages.append(text);
            });
        }

        QString lastPopup() const
        {
            return sender.calls.isEmpty() ? QString() : sender.calls.last().text;
        }

        FakeNotificationSender sender;
        FakeWindowState window;
        QStringList messages;
        Rust::GroupNotifier notifier;
    };

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void noWindowGivesAPopupAndAWindowGivesAMessage()
    {
        Fixture f;
        feedEvent("memberJoined", QStringLiteral("Sam"));
        QCOMPARE(f.sender.count(Kind::GroupMember), 1);
        QCOMPARE(f.lastPopup(), QStringLiteral("Sam joined the group"));
        QVERIFY(f.messages.isEmpty());

        f.window.active = true;
        QTest::qWait(kInterval + 40);
        feedEvent("memberLeft", QStringLiteral("Sam"));
        QCOMPARE(f.sender.count(Kind::GroupMember), 1);
        QCOMPARE(f.messages, QStringList{QStringLiteral("Sam left the group")});
    }

    void theTextOfEachNotice()
    {
        // The numbers are the values of NoticeAction: Next 1, Previous 2, Seek 3, Pause 4, Resume 5, Clear 6.
        const QList<std::pair<int, QString>> cases{
            {1, QStringLiteral("Sam skipped the song")},
            {2, QStringLiteral("Sam went back")},
            {4, QStringLiteral("Sam paused")},
            {5, QStringLiteral("Sam resumed")},
            {3, QStringLiteral("Sam moved the position")},
            {6, QStringLiteral("Sam cleared the queue")},
        };
        Fixture f;
        f.window.active = true;
        for (const auto &[action, text] : cases) {
            feedEvent("notice", QStringLiteral("Sam"), QString(), action);
            QCOMPARE(f.messages.last(), text);
            QTest::qWait(kInterval + 40);
        }
        QCOMPARE(f.sender.calls.size(), 0);
    }

    void theSuggestionTextsAndTheRoles()
    {
        Fixture f;
        // Not the host: no text.
        feedEvent("suggestionAdded", QStringLiteral("Sam"), QStringLiteral("Blue"));
        QCOMPARE(f.sender.calls.size(), 0);

        feedState(roleHost, true, modeHostControl);
        feedEvent("suggestionAdded", QStringLiteral("Sam"), QStringLiteral("Blue"));
        QCOMPARE(f.lastPopup(), QStringLiteral("Sam suggested Blue"));

        QTest::qWait(kInterval + 40);
        feedEvent("suggestionResolved", QStringLiteral("Me"), QStringLiteral("Red"), endAccepted);
        QCOMPARE(f.lastPopup(), QStringLiteral("Red was added to the queue"));
        QTest::qWait(kInterval + 40);
        feedEvent("suggestionResolved", QStringLiteral("Me"), QStringLiteral("Red"), endRejected);
        QCOMPARE(f.lastPopup(), QStringLiteral("Red was not added"));
        QTest::qWait(kInterval + 40);
        const int before = f.sender.calls.size();
        feedEvent("suggestionResolved", QStringLiteral("Me"), QStringLiteral("Red"), endWithdrawn);
        QCOMPARE(f.sender.calls.size(), before);
    }

    void aSongThatCannotPlay()
    {
        Fixture f;
        f.window.active = true;
        feedEvent("songSkipped", QStringLiteral("s1"), QStringLiteral("Blue"));
        QCOMPARE(f.messages, QStringList{QStringLiteral("Blue cannot play on this device")});
        QCOMPARE(f.sender.calls.size(), 0);
        QTest::qWait(kInterval + 40);
        f.window.active = false;
        feedEvent("songSkipped", QStringLiteral("s1"), QStringLiteral("Blue"));
        QCOMPARE(f.lastPopup(), QStringLiteral("Blue cannot play on this device"));
    }

    void refusalsAreMessagesOnly()
    {
        for (const bool active : {true, false}) {
            Fixture f;
            f.window.active = active;
            feedEvent("commandRefused", QString(), QString(), resultNotAllowed);
            feedEvent("commandRefused", QStringLiteral("Sam"), QString(), resultStale);
            QCOMPARE(f.messages.size(), 2);
            QCOMPARE(f.messages.last(), QStringLiteral("Sam changed the playback first."));
            QCOMPARE(f.sender.calls.size(), 0);
        }
    }

    void anUnavailableGroupIsAMessageOnly()
    {
        for (const bool active : {true, false}) {
            Fixture f;
            f.window.active = active;
            feedEvent("unavailable");
            QCOMPARE(f.messages, QStringList{QStringLiteral("Listen together is not available in offline mode.")});
            QCOMPARE(f.sender.calls.size(), 0);
        }
    }

    void errorsAlwaysGiveAPopup()
    {
        for (const bool active : {true, false}) {
            Fixture f;
            f.window.active = active;
            f.notifier.setNotifyGroupEvents(false);
            feedEvent("sessionEnded", QString(), QString(), errorSessionEnded);
            QCOMPARE(f.lastPopup(), QStringLiteral("The host ended the group."));
            feedEvent("sessionEnded", QString(), QString(), errorKicked);
            QCOMPARE(f.lastPopup(), QStringLiteral("The host removed you from the group."));
            feedEvent("sessionEnded", QString(), QString(), errorConnectionLost);
            QCOMPARE(f.lastPopup(), QStringLiteral("The connection to the group was lost."));
            QCOMPARE(f.sender.count(Kind::GroupError), 3);
            QVERIFY(f.messages.isEmpty());
        }
    }

    void aNewJoinAfterALossIsShownInTheWindowEvenWithoutGroupEvents()
    {
        Fixture f;
        f.window.active = true;
        f.notifier.setNotifyGroupEvents(false);
        feedEvent("reconnected");
        QCOMPARE(f.messages, QStringList{QStringLiteral("Connected to the group again.")});
        QCOMPARE(f.sender.calls.size(), 0);
    }

    void aFailedJoinIsAPopupOnlyWithoutTheDialog()
    {
        Fixture f;
        f.notifier.setJoinDialogOpen(true);
        feedEvent("joinFailed", QString(), QString(), errorWrongKey);
        QCOMPARE(f.sender.calls.size(), 0);
        f.notifier.setJoinDialogOpen(false);
        feedEvent("joinFailed", QString(), QString(), errorWrongKey);
        QCOMPARE(f.sender.count(Kind::GroupError), 1);
        QCOMPARE(f.lastPopup(), QStringLiteral("The join key is not correct."));
    }

    void theOptionTurnsOffTheEventsOnly()
    {
        Fixture f;
        f.notifier.setNotifyGroupEvents(false);
        feedEvent("memberJoined", QStringLiteral("Sam"));
        feedEvent("notice", QStringLiteral("Sam"), QString(), 1);
        feedEvent("songSkipped", QStringLiteral("s1"), QStringLiteral("Blue"));
        f.window.active = true;
        feedEvent("memberLeft", QStringLiteral("Sam"));
        QCOMPARE(f.sender.calls.size(), 0);
        QVERIFY(f.messages.isEmpty());
        // The answers to actions of the user stay.
        feedEvent("commandRefused", QString(), QString(), resultNotAllowed);
        feedEvent("suggested", QString(), QString(), 2);
        QCOMPARE(f.messages, (QStringList{QStringLiteral("Only the host controls this group."), QStringLiteral("Suggested to the group")}));
    }

    void aBurstOfTheSameKindIsOneMessage()
    {
        Fixture f;
        feedEvent("memberJoined", QStringLiteral("A"));
        feedEvent("memberJoined", QStringLiteral("B"));
        feedEvent("memberLeft", QStringLiteral("C"));
        feedEvent("memberJoined", QStringLiteral("D"));
        // The first goes out at once. A different kind is not held.
        QCOMPARE(f.sender.count(Kind::GroupMember), 1);
        feedEvent("notice", QStringLiteral("A"), QString(), 4);
        QCOMPARE(f.sender.count(Kind::GroupNotice), 1);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.count(Kind::GroupMember), 2, 2000);
        QCOMPARE(f.lastPopup().isEmpty(), false);
        QCOMPARE(f.sender.calls.at(f.sender.calls.size() - 1).text, QStringLiteral("3 more group events"));
        // After the burst the interval runs again, and one waiting message goes out as it is.
        feedEvent("memberLeft", QStringLiteral("E"));
        QCOMPARE(f.sender.count(Kind::GroupMember), 2);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.count(Kind::GroupMember), 3, 2000);
        QCOMPARE(f.sender.calls.last().text, QStringLiteral("E left the group"));
        // Without waiting messages, the interval ends and the next message goes out at once.
        QTest::qWait(2 * kInterval + 40);
        feedEvent("memberLeft", QStringLiteral("F"));
        QCOMPARE(f.sender.count(Kind::GroupMember), 4);
    }

    void messagesInTheWindowAreCoalescedToo()
    {
        Fixture f;
        f.window.active = true;
        for (const QString &name : {QStringLiteral("A"), QStringLiteral("B"), QStringLiteral("C")}) {
            feedEvent("memberJoined", name);
        }
        QCOMPARE(f.messages, QStringList{QStringLiteral("A joined the group")});
        QTRY_COMPARE_WITH_TIMEOUT(f.messages.size(), 2, 2000);
        QCOMPARE(f.messages.last(), QStringLiteral("2 more group events"));
    }

    void aModeChangeOutsideOfAGroupGivesNothing()
    {
        Fixture f;
        feedState(0, false, modeEqual);
        feedState(0, false, modeHostControl);
        QCOMPARE(f.sender.calls.size(), 0);
        // The host made the change itself.
        feedState(roleHost, true, modeEqual);
        feedState(roleHost, true, modeHostControl);
        QCOMPARE(f.sender.calls.size(), 0);
    }

    /// The Rust object has the contract of the C++ class (GroupNotifier.json: the property and the signals).
    void theContractOfGroupNotifierStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/GroupNotifier.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "GroupNotifier.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::GroupNotifier::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestGroupNotifierRs)
#include "tst_groupnotifier.moc"
