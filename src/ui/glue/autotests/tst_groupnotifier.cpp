// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of GroupNotifier with a fake sender and a fake window state. The group signals are emitted by the test.
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "group/groupplayback.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/autotests/fakenotificationsender.h"
#include "ui/glue/groupnotifier.h"

#include <KConfig>
#include <KSharedConfig>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;
using Kind = NotificationSender::Kind;

namespace
{
constexpr int kInterval = 60;

Suggestion makeSuggestion(const QString &member, const QString &title)
{
    Suggestion suggestion;
    suggestion.suggestionId = 1;
    suggestion.memberId = 1;
    suggestion.memberName = member;
    suggestion.song.songId = QStringLiteral("s1");
    suggestion.song.title = title;
    return suggestion;
}
} // namespace

class TestGroupNotifier : public QObject
{
    Q_OBJECT

private:
    struct Fixture {
        explicit Fixture(const QString &configFile)
            : settings(KSharedConfig::openConfig(configFile, KConfig::SimpleConfig))
        {
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            player.initialize(options);
            controller = std::make_unique<PlaybackController>(&player, &queue);
            group = std::make_unique<GroupPlayback>(*controller, GroupPlayback::Config{});
            auto fake = std::make_unique<FakeNotificationSender>();
            sender = fake.get();
            notifier = std::make_unique<GroupNotifier>(group.get(), &settings, &window, std::move(fake));
            notifier->setInterval(kInterval);
            QObject::connect(notifier.get(), &GroupNotifier::message, notifier.get(), [this](const QString &text) {
                messages.append(text);
            });
        }

        QString lastPopup() const
        {
            return sender->calls.isEmpty() ? QString() : sender->calls.last().text;
        }

        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        std::unique_ptr<GroupPlayback> group;
        AppSettings settings;
        FakeWindowState window;
        FakeNotificationSender *sender = nullptr;
        std::unique_ptr<GroupNotifier> notifier;
        QStringList messages;
    };

    QTemporaryDir m_config;
    int m_counter = 0;

    QString configFile()
    {
        return m_config.filePath(QStringLiteral("rc%1").arg(++m_counter));
    }

private Q_SLOTS:
    void initTestCase()
    {
        setlocale(LC_NUMERIC, "C");
        QVERIFY(m_config.isValid());
    }

    void noWindowGivesAPopupAndAWindowGivesAMessage()
    {
        Fixture f(configFile());
        Q_EMIT f.group->memberJoined(QStringLiteral("Sam"));
        QCOMPARE(f.sender->count(Kind::GroupMember), 1);
        QCOMPARE(f.lastPopup(), QStringLiteral("Sam joined the group"));
        QVERIFY(f.messages.isEmpty());

        f.window.active = true;
        QTest::qWait(kInterval + 40);
        Q_EMIT f.group->memberLeft(QStringLiteral("Sam"));
        QCOMPARE(f.sender->count(Kind::GroupMember), 1);
        QCOMPARE(f.messages, QStringList{QStringLiteral("Sam left the group")});
    }

    void theTextOfEachNotice()
    {
        const QList<std::pair<NoticeAction, QString>> cases{
            {NoticeAction::Next, QStringLiteral("Sam skipped the song")},
            {NoticeAction::Previous, QStringLiteral("Sam went back")},
            {NoticeAction::Pause, QStringLiteral("Sam paused")},
            {NoticeAction::Resume, QStringLiteral("Sam resumed")},
            {NoticeAction::Seek, QStringLiteral("Sam moved the position")},
            {NoticeAction::Clear, QStringLiteral("Sam cleared the queue")},
        };
        Fixture f(configFile());
        f.window.active = true;
        for (const auto &[action, text] : cases) {
            Q_EMIT f.group->notice(Notice{QStringLiteral("Sam"), action});
            QCOMPARE(f.messages.last(), text);
            QTest::qWait(kInterval + 40);
        }
        QCOMPARE(f.sender->calls.size(), 0);
    }

    void theSuggestionTextsAndTheRoles()
    {
        Fixture f(configFile());
        // Not the host: no text.
        Q_EMIT f.group->suggestionAdded(makeSuggestion(QStringLiteral("Sam"), QStringLiteral("Blue")));
        QCOMPARE(f.sender->calls.size(), 0);

        QVERIFY(f.group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::HostControl));
        Q_EMIT f.group->suggestionAdded(makeSuggestion(QStringLiteral("Sam"), QStringLiteral("Blue")));
        QCOMPARE(f.lastPopup(), QStringLiteral("Sam suggested Blue"));

        QTest::qWait(kInterval + 40);
        Q_EMIT f.group->suggestionResolved(makeSuggestion(QStringLiteral("Me"), QStringLiteral("Red")), SuggestionEnd::Accepted);
        QCOMPARE(f.lastPopup(), QStringLiteral("Red was added to the queue"));
        QTest::qWait(kInterval + 40);
        Q_EMIT f.group->suggestionResolved(makeSuggestion(QStringLiteral("Me"), QStringLiteral("Red")), SuggestionEnd::Rejected);
        QCOMPARE(f.lastPopup(), QStringLiteral("Red was not added"));
        QTest::qWait(kInterval + 40);
        const int before = f.sender->calls.size();
        Q_EMIT f.group->suggestionResolved(makeSuggestion(QStringLiteral("Me"), QStringLiteral("Red")), SuggestionEnd::Withdrawn);
        QCOMPARE(f.sender->calls.size(), before);
    }

    void aSongThatCannotPlay()
    {
        Fixture f(configFile());
        f.window.active = true;
        Q_EMIT f.group->songSkippedLocally(QStringLiteral("s1"), QStringLiteral("Blue"), QStringLiteral("x"));
        QCOMPARE(f.messages, QStringList{QStringLiteral("Blue cannot play on this device")});
        QCOMPARE(f.sender->calls.size(), 0);
        QTest::qWait(kInterval + 40);
        f.window.active = false;
        Q_EMIT f.group->songSkippedLocally(QStringLiteral("s1"), QStringLiteral("Blue"), QStringLiteral("x"));
        QCOMPARE(f.lastPopup(), QStringLiteral("Blue cannot play on this device"));
    }

    void refusalsAreMessagesOnly()
    {
        for (const bool active : {true, false}) {
            Fixture f(configFile());
            f.window.active = active;
            Q_EMIT f.group->commandRefused(CommandResult::NotAllowed, QString());
            Q_EMIT f.group->commandRefused(CommandResult::Stale, QStringLiteral("Sam"));
            QCOMPARE(f.messages.size(), 2);
            QCOMPARE(f.messages.last(), QStringLiteral("Sam changed the playback first."));
            QCOMPARE(f.sender->calls.size(), 0);
        }
    }

    void anUnavailableGroupIsAMessageOnly()
    {
        for (const bool active : {true, false}) {
            Fixture f(configFile());
            f.window.active = active;
            Q_EMIT f.group->unavailable();
            QCOMPARE(f.messages, QStringList{QStringLiteral("Listen together is not available in offline mode.")});
            QCOMPARE(f.sender->calls.size(), 0);
        }
    }

    void errorsAlwaysGiveAPopup()
    {
        for (const bool active : {true, false}) {
            Fixture f(configFile());
            f.window.active = active;
            f.settings.setNotifyGroupEvents(false);
            Q_EMIT f.group->sessionEnded(GroupGuestTransport::Error::SessionEnded);
            QCOMPARE(f.lastPopup(), QStringLiteral("The host ended the group."));
            Q_EMIT f.group->sessionEnded(GroupGuestTransport::Error::Kicked);
            QCOMPARE(f.lastPopup(), QStringLiteral("The host removed you from the group."));
            Q_EMIT f.group->sessionEnded(GroupGuestTransport::Error::ConnectionLost);
            QCOMPARE(f.lastPopup(), QStringLiteral("The connection to the group was lost."));
            QCOMPARE(f.sender->count(Kind::GroupError), 3);
            QVERIFY(f.messages.isEmpty());
        }
    }

    void aNewJoinAfterALossIsShownInTheWindowEvenWithoutGroupEvents()
    {
        Fixture f(configFile());
        f.window.active = true;
        f.settings.setNotifyGroupEvents(false);
        Q_EMIT f.group->reconnected();
        QCOMPARE(f.messages, QStringList{QStringLiteral("Connected to the group again.")});
        QCOMPARE(f.sender->calls.size(), 0);
    }

    void aFailedJoinIsAPopupOnlyWithoutTheDialog()
    {
        Fixture f(configFile());
        f.notifier->setJoinDialogOpen(true);
        Q_EMIT f.group->joinFailed(GroupGuestTransport::Error::WrongKey);
        QCOMPARE(f.sender->calls.size(), 0);
        f.notifier->setJoinDialogOpen(false);
        Q_EMIT f.group->joinFailed(GroupGuestTransport::Error::WrongKey);
        QCOMPARE(f.sender->count(Kind::GroupError), 1);
        QCOMPARE(f.lastPopup(), QStringLiteral("The join key is not correct."));
    }

    void theOptionTurnsOffTheEventsOnly()
    {
        Fixture f(configFile());
        f.settings.setNotifyGroupEvents(false);
        Q_EMIT f.group->memberJoined(QStringLiteral("Sam"));
        Q_EMIT f.group->notice(Notice{QStringLiteral("Sam"), NoticeAction::Next});
        Q_EMIT f.group->songSkippedLocally(QStringLiteral("s1"), QStringLiteral("Blue"), QString());
        f.window.active = true;
        Q_EMIT f.group->memberLeft(QStringLiteral("Sam"));
        QCOMPARE(f.sender->calls.size(), 0);
        QVERIFY(f.messages.isEmpty());
        // The answers to actions of the user stay.
        Q_EMIT f.group->commandRefused(CommandResult::NotAllowed, QString());
        Q_EMIT f.group->suggested(2);
        QCOMPARE(f.messages, (QStringList{QStringLiteral("Only the host controls this group."), QStringLiteral("Suggested to the group")}));
        QVERIFY(f.settings.notifyGroupEvents() == false);
    }

    void aBurstOfTheSameKindIsOneMessage()
    {
        Fixture f(configFile());
        Q_EMIT f.group->memberJoined(QStringLiteral("A"));
        Q_EMIT f.group->memberJoined(QStringLiteral("B"));
        Q_EMIT f.group->memberLeft(QStringLiteral("C"));
        Q_EMIT f.group->memberJoined(QStringLiteral("D"));
        // The first goes out at once. A different kind is not held.
        QCOMPARE(f.sender->count(Kind::GroupMember), 1);
        Q_EMIT f.group->notice(Notice{QStringLiteral("A"), NoticeAction::Pause});
        QCOMPARE(f.sender->count(Kind::GroupNotice), 1);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->count(Kind::GroupMember), 2, 2000);
        QCOMPARE(f.lastPopup().isEmpty(), false);
        QCOMPARE(f.sender->calls.at(f.sender->calls.size() - 1).text, QStringLiteral("3 more group events"));
        // After the burst the interval runs again, and one waiting message goes out as it is.
        Q_EMIT f.group->memberLeft(QStringLiteral("E"));
        QCOMPARE(f.sender->count(Kind::GroupMember), 2);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender->count(Kind::GroupMember), 3, 2000);
        QCOMPARE(f.sender->calls.last().text, QStringLiteral("E left the group"));
        // Without waiting messages, the interval ends and the next message goes out at once.
        QTest::qWait(2 * kInterval + 40);
        Q_EMIT f.group->memberLeft(QStringLiteral("F"));
        QCOMPARE(f.sender->count(Kind::GroupMember), 4);
    }

    void messagesInTheWindowAreCoalescedToo()
    {
        Fixture f(configFile());
        f.window.active = true;
        for (const QString &name : {QStringLiteral("A"), QStringLiteral("B"), QStringLiteral("C")}) {
            Q_EMIT f.group->memberJoined(name);
        }
        QCOMPARE(f.messages, QStringList{QStringLiteral("A joined the group")});
        QTRY_COMPARE_WITH_TIMEOUT(f.messages.size(), 2, 2000);
        QCOMPARE(f.messages.last(), QStringLiteral("2 more group events"));
    }

    void aModeChangeOutsideOfAGroupGivesNothing()
    {
        Fixture f(configFile());
        Q_EMIT f.group->modeChanged();
        QCOMPARE(f.sender->calls.size(), 0);
        // The host made the change itself.
        QVERIFY(f.group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        f.group->setMode(GroupMode::HostControl);
        QCOMPARE(f.sender->calls.size(), 0);
    }
};

QTEST_MAIN(TestGroupNotifier)
#include "tst_groupnotifier.moc"
