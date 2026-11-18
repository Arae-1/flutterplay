// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the group interface with the real QML of the application, the fake server, the fake discovery, and the offscreen platform.
// One test device is a second playback object in the same process. The two devices talk through localhost.
#include "uifixture.h"

#include "group/discoveryrecord.h"
#include "group/groupbrowser.h"
#include "group/groupplayback.h"
#include "ui/glue/groupnotifier.h"
#include "ui/glue/grouptext.h"

#include <KConfigGroup>
#include <KIconTheme>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QApplication>
#include <QClipboard>
#include <QRegularExpression>
#include <QDir>
#include <QIcon>
#include <QQmlProperty>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTcpServer>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <clocale>

using namespace Araeplay;

namespace
{
/// The second device of a test: a session and a playback object that have no window.
struct Peer {
    Peer(const QTemporaryDir &directory, Testing::FakeNavidrome &server)
        : session(directory.filePath(QStringLiteral("data")), directory.filePath(QStringLiteral("cache")), &credentials)
        , playback(&session)
        , fakeServer(server)
    {
        playback.setGroupDiscovery(&publisher, &browserBackend);
    }

    bool start()
    {
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        if (!playback.initialize(options)) {
            return false;
        }
        session.start();
        session.connectToServer(QStringLiteral("Peer"), fakeServer.url().toString(), fakeServer.user, fakeServer.password);
        session.confirmPlainHttp();
        return QTest::qWaitFor([this]() { return session.state() == Session::Ready; }, 15'000)
            && QTest::qWaitFor([this]() { return !session.isSyncing(); }, 30'000);
    }

    GroupPlayback *group() const
    {
        return playback.group();
    }

    Testing::MemoryCredentialStore credentials;
    Testing::FakePublisher publisher;
    Testing::FakeBrowserBackend browserBackend;
    Session session;
    Playback playback;
    Testing::FakeNavidrome &fakeServer;
};

Song makeSong(int number)
{
    Song song;
    song.id = QStringLiteral("s0-0-%1").arg(number % 3);
    song.title = QStringLiteral("Song %1").arg(number);
    song.artistName = QStringLiteral("Artist %1").arg(number);
    song.albumName = QStringLiteral("Album");
    return song;
}

Discovery::TxtMap record(const QString &name, int members, bool locked, int version = Discovery::recordVersion)
{
    Discovery::GroupRecord groupRecord;
    groupRecord.version = version;
    groupRecord.name = name;
    groupRecord.groupId = QByteArray(16, char(members));
    groupRecord.memberCount = members;
    groupRecord.locked = locked;
    return Discovery::toTxt(groupRecord).value();
}
} // namespace

class TestUiGroup : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_peerDirectory;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    /// The first item with a name below an item.
    static QQuickItem *itemNamed(QQuickItem *root, const QString &name)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        return itemNamed(window->contentItem(), name);
    }

    /// All items with a name, for the parts of a list.
    static QList<QQuickItem *> itemsNamed(QQuickWindow *window, const QString &name)
    {
        QList<QQuickItem *> result;
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                result.append(item);
            }
        }
        return result;
    }

    /// A visible item whose text property is exactly this text.
    static bool findTextItem(QQuickWindow *window, const QString &text)
    {
        const auto items = itemsBelow(window->contentItem());
        return std::ranges::any_of(items, [&text](QQuickItem *item) { return item->isVisible() && item->property("text").toString() == text; });
    }

    static bool visible(QQuickWindow *window, const char *name)
    {
        const QQuickItem *item = itemNamed(window, QString::fromLatin1(name));
        return item && item->isVisible();
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    /// Click the text of a name of the bar. The link is only the text, and the first child of the line is the text.
    static void clickText(QQuickWindow *window, QQuickItem *line)
    {
        click(window, line->childItems().constFirst());
    }

    static bool openPage(QQuickWindow *window, const QString &page)
    {
        return QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page));
    }

    static QObject *currentPage(QQuickWindow *window)
    {
        return window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
    }

    /// An object of the page, also one in a dialog of the page.
    static QObject *inPage(QQuickWindow *window, const QString &name)
    {
        QObject *page = currentPage(window);
        return page ? page->findChild<QObject *>(name) : nullptr;
    }

    static void save(QQuickWindow *window, const QString &name)
    {
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QTest::qWait(500);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    /// Show the side panel with a module, through the settings that the panel follows.
    static void showModule(UiFixture &fixture, const QString &module)
    {
        fixture.settings.setSidePanelModule(module);
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(500);
    }

    /// The host of the test is the peer. The window joins it with the key.
    static bool joinPeer(UiFixture &fixture, Peer &peer, const QString &name)
    {
        fixture.playback.group()->join(QStringLiteral("127.0.0.1"), peer.group()->port(), peer.group()->joinKey(), name);
        return QTest::qWaitFor([&fixture]() { return fixture.playback.group()->inGroup(); }, 10'000);
    }

    /// The peer joins the group of the window.
    static bool peerJoins(UiFixture &fixture, Peer &peer, const QString &name)
    {
        GroupPlayback *host = fixture.playback.group();
        peer.group()->join(QStringLiteral("127.0.0.1"), host->port(), host->joinKey(), name);
        return QTest::qWaitFor([host, &peer]() { return host->memberCount() == 2 && peer.group()->inGroup(); }, 10'000);
    }

    /// The text of an item of the bar, or a text that says that the item is not there or hidden.
    static QString barText(QQuickWindow *window, const char *name)
    {
        const QQuickItem *item = itemNamed(window, QString::fromLatin1(name));
        return item && item->isVisible() ? item->property("text").toString() : QStringLiteral("(hidden)");
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void thePageOffersToHostAndJoinWhenNotInAGroup()
    {
        UiFixture fixture(configFile("page"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("GroupPage"));
        QTRY_VERIFY(visible(window, "notInGroup"));
        QVERIFY(visible(window, "hostGroupButton"));
        QVERIFY(visible(window, "joinGroupButton"));
        QVERIFY(!visible(window, "leaveGroupButton"));
        QVERIFY(!visible(window, "groupHeading"));
        // The side panel module shows the same state and points to the page.
        showModule(fixture, QStringLiteral("group"));
        QTRY_VERIFY(visible(window, "groupOverviewEmpty"));
        QVERIFY(!visible(window, "groupOverview"));
        save(window, QStringLiteral("page-not-in-group"));
    }

    void theHostDialogChecksThePort()
    {
        UiFixture fixture(configFile("hostdialog"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QTRY_VERIFY(visible(window, "hostGroupButton"));

        click(window, itemNamed(window, QStringLiteral("hostGroupButton")));
        QObject *dialog = inPage(window, QStringLiteral("hostGroupDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        auto *nameField = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("groupNameField")));
        auto *portField = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("groupPortField")));
        auto *displayNameField = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("hostDisplayNameField")));
        QVERIFY(nameField && portField && displayNameField);
        // The default group name and the default own name have the user name.
        QCOMPARE(nameField->property("text").toString(), QStringLiteral("%1’s group").arg(fixture.server.user));
        QCOMPARE(displayNameField->property("text").toString(), fixture.server.user);
        QVERIFY(dialog->property("valid").toBool());
        QCOMPARE(dialog->property("port").toInt(), 0);

        const QList<QPair<QString, int>> ports = {{QStringLiteral("0"), 0},        {QStringLiteral(""), 0},         {QStringLiteral("1024"), 1024},
                                                  {QStringLiteral("65535"), 65535}, {QStringLiteral("1023"), -1},    {QStringLiteral("65536"), -1},
                                                  {QStringLiteral("80"), -1},       {QStringLiteral("12ab"), -1},    {QStringLiteral("-5"), -1}};
        for (const auto &[text, port] : ports) {
            portField->setProperty("text", text);
            QCOMPARE(dialog->property("port").toInt(), port);
            QCOMPARE(dialog->property("valid").toBool(), port >= 0);
        }
        // A port in use gives an error in the dialog, and the group does not start.
        QTcpServer busy;
        QVERIFY(busy.listen(QHostAddress::Any, 0));
        portField->setProperty("text", QString::number(busy.serverPort()));
        QObject *start = inPage(window, QStringLiteral("hostStartAction"));
        QVERIFY(start);
        QVERIFY(QMetaObject::invokeMethod(start, "trigger"));
        QVERIFY(!fixture.playback.group()->inGroup());
        QTRY_VERIFY(visible(window, "hostError"));
        QVERIFY(dialog->property("visible").toBool());
        save(window, QStringLiteral("host-dialog-error"));
        busy.close();

        // An empty name is not valid.
        nameField->setProperty("text", QStringLiteral("  "));
        QVERIFY(!dialog->property("valid").toBool());
        nameField->setProperty("text", QStringLiteral("Evening"));
        displayNameField->setProperty("text", QStringLiteral(" "));
        QVERIFY(!dialog->property("valid").toBool());
        displayNameField->setProperty("text", QStringLiteral("Alex"));
        portField->setProperty("text", QString());
        save(window, QStringLiteral("host-dialog"));
        QVERIFY(QMetaObject::invokeMethod(start, "trigger"));
        QVERIFY(fixture.playback.group()->inGroup());
        QCOMPARE(fixture.playback.group()->role(), GroupPlayback::Role::Host);
        QCOMPARE(fixture.playback.group()->groupName(), QStringLiteral("Evening"));
        QCOMPARE(fixture.playback.group()->state().members.first().name, QStringLiteral("Alex"));
        QCOMPARE(fixture.playback.group()->mode(), GroupMode::Equal);
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(visible(window, "groupHeading"));
        QVERIFY(!visible(window, "notInGroup"));
    }

    void theHostDialogStartsAGroupInModeTwo()
    {
        UiFixture fixture(configFile("hostmode"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(openPage(fixture.window, QStringLiteral("GroupPage")));
        QObject *dialog = inPage(fixture.window, QStringLiteral("hostGroupDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "open"));
        auto *modeBox = inPage(fixture.window, QStringLiteral("groupModeBox"));
        QVERIFY(modeBox);
        modeBox->setProperty("currentIndex", 1);
        QVERIFY(QMetaObject::invokeMethod(inPage(fixture.window, QStringLiteral("hostStartAction")), "trigger"));
        QVERIFY(fixture.playback.group()->inGroup());
        QCOMPARE(fixture.playback.group()->mode(), GroupMode::HostControl);
    }

    void theJoinDialogListsTheGroupsAndChecksTheKey()
    {
        UiFixture fixture(configFile("joindialog"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QTRY_VERIFY(visible(window, "joinGroupButton"));

        const QHostAddress address(QStringLiteral("127.0.0.1"));
        fixture.browserBackend.add({QStringLiteral("a"), QStringLiteral("alpha.local"), {address}, 4001, record(QStringLiteral("Open group"), 2, false)});
        fixture.browserBackend.add({QStringLiteral("b"), QStringLiteral("beta.local"), {address}, 4002, record(QStringLiteral("Closed group"), 3, true)});
        fixture.browserBackend.add({QStringLiteral("c"), QStringLiteral("gamma.local"), {address}, 4003, record(QStringLiteral("Future group"), 1, false, 99)});

        click(window, itemNamed(window, QStringLiteral("joinGroupButton")));
        QObject *dialog = inPage(window, QStringLiteral("joinGroupDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(fixture.browserBackend.running);
        QCOMPARE(fixture.playback.group()->browser()->rowCount(), 3);
        QCOMPARE(inPage(window, QStringLiteral("displayNameField"))->property("text").toString(), fixture.server.user);

        auto *list = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("foundGroups")));
        QVERIFY(list);
        QTRY_COMPARE(list->property("count").toInt(), 3);
        // Only the group that accepts members can be chosen.
        QQuickItem *first = nullptr;
        QVERIFY(QMetaObject::invokeMethod(list, "itemAtIndex", Q_RETURN_ARG(QQuickItem *, first), Q_ARG(int, 0)));
        QVERIFY(first);
        QVERIFY(first->isEnabled());
        for (int index : {1, 2}) {
            QQuickItem *item = nullptr;
            QVERIFY(QMetaObject::invokeMethod(list, "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, index)));
            QVERIFY(item);
            QVERIFY(!item->isEnabled());
            QVERIFY(!item->property("reason").toString().isEmpty());
        }
        QVERIFY(!dialog->property("canJoin").toBool());
        click(window, first);
        QCOMPARE(dialog->property("selected").toInt(), 0);
        // Without a valid key the button stays off.
        QVERIFY(!dialog->property("canJoin").toBool());

        // The field takes only digits and letters, six at most, and the case stays.
        auto *keyField = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("joinKeyField")));
        QVERIFY(keyField);
        keyField->forceActiveFocus();
        for (const QChar character : QStringLiteral("aB!3 -z9Qx7")) {
            QTest::keyClick(window, character.toLatin1());
        }
        QCOMPARE(keyField->property("text").toString(), QStringLiteral("aB3z9Q"));
        QVERIFY(dialog->property("keyValid").toBool());
        QVERIFY(dialog->property("canJoin").toBool());
        keyField->setProperty("text", QStringLiteral("aB3z9"));
        QVERIFY(!dialog->property("keyValid").toBool());
        QVERIFY(!dialog->property("canJoin").toBool());
        keyField->setProperty("text", QStringLiteral("aB3z9Q"));
        save(window, QStringLiteral("join-dialog"));

        // The manual address replaces the list.
        click(window, itemNamed(window, QStringLiteral("manualAddressBox")));
        QVERIFY(dialog->property("manual").toBool());
        QVERIFY(!dialog->property("canJoin").toBool());
        inPage(window, QStringLiteral("manualHostField"))->setProperty("text", QStringLiteral("127.0.0.1"));
        inPage(window, QStringLiteral("manualPortField"))->setProperty("text", QStringLiteral("0"));
        QVERIFY(!dialog->property("canJoin").toBool());
        inPage(window, QStringLiteral("manualPortField"))->setProperty("text", QStringLiteral("4001"));
        QVERIFY(dialog->property("canJoin").toBool());
        save(window, QStringLiteral("join-dialog-manual"));

        // The dialog stops the search when it closes.
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!fixture.browserBackend.running);
    }

    void theJoinDialogShowsTheReasonOfAFailureAndJoinsWithTheKey()
    {
        UiFixture fixture(configFile("joinerrors"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QObject *dialog = inPage(window, QStringLiteral("joinGroupDialog"));
        QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(dialog, "open"));
        inPage(window, QStringLiteral("displayNameField"))->setProperty("text", QStringLiteral("Robin"));
        dialog->setProperty("manual", true);
        inPage(window, QStringLiteral("manualHostField"))->setProperty("text", QStringLiteral("127.0.0.1"));
        inPage(window, QStringLiteral("manualPortField"))->setProperty("text", QString::number(peer.group()->port()));

        // A wrong key: the error is in the dialog, and the dialog stays.
        const QString key = peer.group()->joinKey();
        const QString wrong = key == QStringLiteral("zzzzzz") ? QStringLiteral("yyyyyy") : QStringLiteral("zzzzzz");
        inPage(window, QStringLiteral("joinKeyField"))->setProperty("text", wrong);
        QVERIFY(QMetaObject::invokeMethod(inPage(window, QStringLiteral("joinAction")), "trigger"));
        auto *error = qobject_cast<QQuickItem *>(inPage(window, QStringLiteral("joinError")));
        QVERIFY(error);
        QTRY_VERIFY(error->isVisible());
        QCOMPARE(error->property("text").toString(), QStringLiteral("The join key is not correct."));
        QVERIFY(dialog->property("visible").toBool());
        QVERIFY(!fixture.playback.group()->inGroup());
        save(window, QStringLiteral("join-dialog-error"));

        // The right key: the group opens and the dialog closes.
        inPage(window, QStringLiteral("joinKeyField"))->setProperty("text", peer.group()->joinKey());
        QVERIFY(QMetaObject::invokeMethod(inPage(window, QStringLiteral("joinAction")), "trigger"));
        QTRY_VERIFY(fixture.playback.group()->inGroup());
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY(fixture.playback.group()->inGroup());
        QCOMPARE(fixture.playback.group()->role(), GroupPlayback::Role::Member);
        QCOMPARE(fixture.playback.group()->mode(), GroupMode::HostControl);
    }

    void theTextsForTheErrorsAreInOnePlace()
    {
        using Error = GroupGuestTransport::Error;
        QStringList seen;
        for (Error error : {Error::WrongKey, Error::HostFull, Error::Kicked, Error::SessionEnded, Error::ConnectionLost, Error::HandshakeTimeout,
                            Error::VersionMismatch, Error::HostBusy, Error::JoinClosed, Error::HandshakeFailed, Error::HostUnreachable}) {
            const QString text = GroupText::error(int(error));
            QVERIFY2(!text.isEmpty(), qPrintable(QString::number(int(error))));
            QVERIFY2(!seen.contains(text), qPrintable(text));
            seen.append(text);
        }
        QVERIFY(GroupText::error(int(Error::None)).isEmpty());
        QCOMPARE(GroupText::reconnecting(), QStringLiteral("Reconnecting…"));
        QCOMPARE(GroupText::refusal(int(CommandResult::Stale), QStringLiteral("Sam")), QStringLiteral("Sam changed the playback first."));
        QVERIFY(GroupText::refusal(int(CommandResult::Ok), QString()).isEmpty());
        QVERIFY(!GroupText::refusal(int(CommandResult::NotAllowed), QString()).isEmpty());
    }

    void theHostPageShowsMembersKeyModeAndSuggestions()
    {
        UiFixture fixture(configFile("hostpage"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("Evening"), QStringLiteral("Evening"), GroupMode::Equal));
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QVERIFY(peerJoins(fixture, peer, QStringLiteral("Sam")));
        group->add(makeSong(1));
        group->add(makeSong(2));

        // The header, the key with its copy button, the leave button, and the mode box.
        QTRY_VERIFY(visible(window, "groupHeading"));
        QCOMPARE(itemNamed(window, QStringLiteral("groupHeading"))->property("text").toString(), QStringLiteral("Evening"));
        QVERIFY(visible(window, "joinKeyRow"));
        QCOMPARE(itemNamed(window, QStringLiteral("joinKeyLabel"))->property("text").toString(), group->joinKey());
        QVERIFY(visible(window, "copyJoinKeyButton"));
        QVERIFY(visible(window, "modeBox"));
        QVERIFY(!visible(window, "modeLabel"));
        QCOMPARE(itemNamed(window, QStringLiteral("leaveGroupButton"))->property("text").toString(), QStringLiteral("End group"));
        // The host has no audio offset: it is the clock of the group.
        QVERIFY(!visible(window, "latencyOffsetSpinBox"));
        QVERIFY(visible(window, "muteSwitch"));
        QTRY_COMPARE(itemsNamed(window, QStringLiteral("memberRow")).size(), 2);
        // The host cannot kick itself. The one kick button is for the member.
        QCOMPARE(itemsNamed(window, QStringLiteral("kickButton")).size(), 2);
        int kickVisible = 0;
        for (QQuickItem *button : itemsNamed(window, QStringLiteral("kickButton"))) {
            kickVisible += button->isVisible();
        }
        QCOMPARE(kickVisible, 1);
        // Mode 1 has no suggestions section.
        QVERIFY(!visible(window, "noSuggestions"));
        save(window, QStringLiteral("page-host-mode1"));

        // The mode switch takes effect at once.
        auto *modeBox = itemNamed(window, QStringLiteral("modeBox"));
        modeBox->setProperty("currentIndex", 1);
        QVERIFY(QMetaObject::invokeMethod(modeBox, "activated", Q_ARG(int, 1)));
        QCOMPARE(group->mode(), GroupMode::HostControl);
        QTRY_COMPARE(peer.group()->mode(), GroupMode::HostControl);
        QTRY_VERIFY(visible(window, "noSuggestions"));

        // A suggestion of the member has three buttons for the host.
        peer.group()->suggest(makeSong(7));
        QTRY_COMPARE(group->suggestionCount(), 1);
        QTRY_COMPARE(itemsNamed(window, QStringLiteral("suggestionRow")).size(), 1);
        auto isShown = [&](const QString &name) {
            int count = 0;
            for (QQuickItem *item : itemsNamed(window, name)) {
                count += item->isVisible();
            }
            return count;
        };
        QCOMPARE(isShown(QStringLiteral("acceptNextButton")), 1);
        QCOMPARE(isShown(QStringLiteral("acceptEndButton")), 1);
        QCOMPARE(isShown(QStringLiteral("rejectButton")), 1);
        QCOMPARE(isShown(QStringLiteral("withdrawButton")), 0);
        save(window, QStringLiteral("page-host-mode2"));
        click(window, itemsNamed(window, QStringLiteral("acceptEndButton")).constFirst());
        QTRY_COMPARE(group->suggestionCount(), 0);
        QCOMPARE(group->queue()->rowCount(), 3);

        // The kick removes the member and changes the key. The page shows the new key.
        const QString oldKey = group->joinKey();
        for (QQuickItem *button : itemsNamed(window, QStringLiteral("kickButton"))) {
            if (button->isVisible()) {
                click(window, button);
            }
        }
        QTRY_COMPARE(group->memberCount(), 1);
        QVERIFY(group->joinKey() != oldKey);
        QTRY_COMPARE(itemNamed(window, QStringLiteral("joinKeyLabel"))->property("text").toString(), group->joinKey());
    }

    void theCopyButtonPutsTheJoinKeyOnTheClipboardAndShowsAMessage()
    {
        UiFixture fixture(configFile("copykey"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("Evening"), QStringLiteral("Evening"), GroupMode::Equal));
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QTRY_VERIFY(visible(window, "copyJoinKeyButton"));
        QGuiApplication::clipboard()->clear();

        // A call of a function that the page does not have is a warning of the QML engine.
        QTest::failOnWarning(QRegularExpression(QStringLiteral("is not a function")));
        click(window, itemNamed(window, QStringLiteral("copyJoinKeyButton")));
        QTRY_COMPARE(QGuiApplication::clipboard()->text(), group->joinKey());
        QTRY_VERIFY(findTextItem(window, QStringLiteral("Join key copied")));
    }

    void theHostConfirmsBeforeTheGroupEnds()
    {
        UiFixture fixture(configFile("endgroup"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("Evening"), QStringLiteral("Evening"), GroupMode::Equal));
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QTRY_VERIFY(visible(window, "leaveGroupButton"));

        click(window, itemNamed(window, QStringLiteral("leaveGroupButton")));
        QObject *dialog = inPage(window, QStringLiteral("endGroupDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(group->inGroup());
        save(window, QStringLiteral("end-group-dialog"));
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QVERIFY(group->inGroup());

        click(window, itemNamed(window, QStringLiteral("leaveGroupButton")));
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(inPage(window, QStringLiteral("endGroupConfirmAction")), "trigger"));
        QVERIFY(!group->inGroup());
        QTRY_VERIFY(visible(window, "notInGroup"));
    }

    void aMemberLeavesWithoutAConfirmation()
    {
        UiFixture fixture(configFile("memberleave"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QTRY_VERIFY(visible(window, "leaveGroupButton"));
        QCOMPARE(itemNamed(window, QStringLiteral("leaveGroupButton"))->property("text").toString(), QStringLiteral("Leave group"));
        // A member has no key, no mode box, no kick buttons, and sets the offset of its audio device.
        QVERIFY(!visible(window, "joinKeyRow"));
        QVERIFY(!visible(window, "modeBox"));
        QVERIFY(visible(window, "modeLabel"));
        QVERIFY(visible(window, "latencyOffsetSpinBox"));
        for (QQuickItem *button : itemsNamed(window, QStringLiteral("kickButton"))) {
            QVERIFY(!button->isVisible());
        }
        save(window, QStringLiteral("page-member-mode1"));

        click(window, itemNamed(window, QStringLiteral("leaveGroupButton")));
        QVERIFY(!fixture.playback.group()->inGroup());
        QVERIFY(!inPage(window, QStringLiteral("endGroupDialog"))->property("visible").toBool());
    }

    void groupEventsAreMessagesInTheActiveWindow()
    {
        UiFixture fixture(configFile("messages"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        QSignalSpy messages(fixture.groupNotifier.get(), &GroupNotifier::message);
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QQuickWindow *window = fixture.window;

        // The host of the group changes the mode: the member gets a message in the window and no notification of the desktop.
        peer.group()->setMode(GroupMode::HostControl);
        QTRY_VERIFY(!messages.isEmpty());
        QCOMPARE(messages.last().at(0).toString(), QStringLiteral("The host switched to Host controls, others suggest"));
        QCOMPARE(fixture.groupSender->calls.size(), 0);
        save(window, QStringLiteral("message-mode"));

        // The window is not active: the same event is a notification of the desktop.
        fixture.windowState.active = false;
        QTest::qWait(GroupNotifier::kIntervalMs + 100);
        peer.group()->setMode(GroupMode::Equal);
        QTRY_COMPARE(fixture.groupSender->count(NotificationSender::Kind::GroupNotice), 1);
        QCOMPARE(fixture.groupSender->calls.last().text, QStringLiteral("The host switched to Everyone controls"));
        QCOMPARE(messages.size(), 1);
        fixture.windowState.active = true;

        // The host ends the group: always a notification of the desktop, and the window is in the state without a group.
        peer.group()->leave();
        QTRY_VERIFY(!fixture.playback.group()->inGroup());
        QCOMPARE(fixture.groupSender->calls.last().kind, NotificationSender::Kind::GroupError);
        QCOMPARE(fixture.groupSender->calls.last().text, QStringLiteral("The host ended the group."));
    }

    void theBarShowsTheGroupAndTheModeSwitchesTheControlsOff()
    {
        UiFixture fixture(configFile("bar"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        peer.group()->add(makeSong(1));
        peer.group()->add(makeSong(2));
        QQuickWindow *window = fixture.window;
        QVERIFY(!visible(window, "groupChip"));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        GroupPlayback *group = fixture.playback.group();
        QTRY_COMPARE(group->queue()->rowCount(), 2);

        auto *chip = itemNamed(window, QStringLiteral("groupChip"));
        QVERIFY(chip);
        QTRY_VERIFY(chip->isVisible());
        QCOMPARE(chip->property("text").toString(), QStringLiteral("Sam’s group"));
        // Mode 1: the member controls the playback.
        QVERIFY(group->canControl());
        QTRY_VERIFY(itemNamed(window, QStringLiteral("playPauseButton"))->isEnabled());
        save(window, QStringLiteral("bar-chip-mode1"));

        peer.group()->setMode(GroupMode::HostControl);
        QTRY_VERIFY(!group->canControl());
        for (const char *name : {"previousButton", "playPauseButton", "nextButton"}) {
            QVERIFY2(!itemNamed(window, QString::fromLatin1(name))->isEnabled(), name);
        }
        save(window, QStringLiteral("bar-chip-mode2"));

        // A click on the chip opens the page.
        click(window, chip);
        QTRY_COMPARE(window->property("currentSection").toString(), QStringLiteral("GroupPage"));

        peer.group()->setMode(GroupMode::Equal);
        QTRY_VERIFY(itemNamed(window, QStringLiteral("playPauseButton"))->isEnabled());
        group->leave();
        QTRY_VERIFY(!chip->isVisible());
    }

    void theBarShowsTitleArtistAndAlbumOfTheSongOfTheGroup()
    {
        UiFixture fixture(configFile("barnames"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        const auto checkBar = [window](const Song &song) {
            QTRY_COMPARE(barText(window, "barTitle"), song.title);
            QTRY_COMPARE(barText(window, "barArtist"), song.artistName);
            QTRY_COMPARE(barText(window, "barAlbum"), song.albumName);
        };

        // The window is a guest. The song starts after the join.
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        peer.group()->add(makeSong(1));
        peer.group()->add(makeSong(2));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QTRY_COMPARE(group->queue()->rowCount(), 2);
        peer.group()->playItem(qobject_cast<GroupQueueModel *>(peer.group()->queue())->itemIdAt(0));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.playback.controller()->queue()->currentSong().id, makeSong(1).id, 15'000);
        checkBar(makeSong(1));
        group->leave();
        QTRY_VERIFY(!group->inGroup());
        peer.group()->leave();

        // The window is the host.
        QVERIFY(group->host(QStringLiteral("Own group"), QStringLiteral("Robin"), GroupMode::Equal));
        group->add(makeSong(2));
        group->add(makeSong(1));
        QTRY_COMPARE(group->queue()->rowCount(), 2);
        group->playItem(qobject_cast<GroupQueueModel *>(group->queue())->itemIdAt(0));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.playback.controller()->queue()->currentSong().id, makeSong(2).id, 15'000);
        checkBar(makeSong(2));

        // A late joiner gets the song that already plays, with the same names.
        QVERIFY(peerJoins(fixture, peer, QStringLiteral("Sam")));
        QTRY_COMPARE_WITH_TIMEOUT(peer.playback.controller()->queue()->currentSong().id, makeSong(2).id, 15'000);
        const Song joined = peer.playback.controller()->queue()->currentSong();
        QCOMPARE(joined.title, makeSong(2).title);
        QCOMPARE(joined.artistName, makeSong(2).artistName);
        QCOMPARE(joined.albumName, makeSong(2).albumName);
        group->leave();
    }

    void theNamesOfTheSongOfTheGroupBecomeLinksAfterTheLookup()
    {
        UiFixture fixture(configFile("barlinks"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        Song missing = makeSong(3);
        missing.id = QStringLiteral("s9-9-9"); // The server does not know this song.
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        peer.group()->add(makeSong(1));
        peer.group()->add(makeSong(2));
        peer.group()->add(missing);
        auto *artist = itemNamed(window, QStringLiteral("barArtist"));
        auto *album = itemNamed(window, QStringLiteral("barAlbum"));
        QVERIFY(artist);
        QVERIFY(album);

        // The state of the links each time that the song changes, before the server has answered.
        QList<bool> clickableAtChange;
        QObject guard;
        connect(fixture.playback.controller(), &PlaybackController::currentSongInfoChanged, &guard, [&]() {
            clickableAtChange.append(artist->property("linked").toBool() || album->property("linked").toBool());
        });
        // The first song of the group is the current song after the join.
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QTRY_COMPARE(group->queue()->rowCount(), 3);
        QTRY_COMPARE(barText(window, "barTitle"), makeSong(1).title);
        QCOMPARE(barText(window, "barArtist"), makeSong(1).artistName);
        QVERIFY(!clickableAtChange.isEmpty());
        QVERIFY2(!clickableAtChange.first(), "the names must be plain text until the lookup has ended");
        QTRY_VERIFY(artist->property("linked").toBool());
        QTRY_VERIFY(album->property("linked").toBool());

        // The artist link opens the page of the artist of the song, and the album link opens the page of the album.
        clickText(window, artist);
        QTRY_COMPARE_WITH_TIMEOUT(currentPage(window)->property("artistId").toString(), QStringLiteral("ar0"), 15000);
        clickText(window, album);
        QTRY_COMPARE_WITH_TIMEOUT(currentPage(window)->property("albumId").toString(), QStringLiteral("al0-0"), 15000);

        const auto play = [&](int row) {
            peer.group()->playItem(qobject_cast<GroupQueueModel *>(peer.group()->queue())->itemIdAt(row));
        };
        const auto waitFor = [&](const QString &title) {
            return QTest::qWaitFor([&]() { return barText(window, "barTitle") == title; }, 15'000);
        };

        // Another song of the group gets its links after its own lookup.
        play(1);
        QVERIFY(waitFor(makeSong(2).title));
        QTRY_VERIFY(artist->property("linked").toBool());
        QTRY_VERIFY(album->property("linked").toBool());

        // A song that the server does not have stays plain text.
        play(2);
        QVERIFY(waitFor(missing.title));
        QTest::qWait(500);
        QVERIFY(!artist->property("linked").toBool());
        QVERIFY(!album->property("linked").toBool());
        QCOMPARE(barText(window, "barArtist"), missing.artistName);
        group->leave();
    }

    void theHeartsOfTheSongsOfTheGroupComeFromTheLibraryOfTheDevice()
    {
        UiFixture fixture(configFile("hearts"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        Song missing = makeSong(4);
        missing.id = QStringLiteral("s9-9-9"); // The server does not know this song.
        // The song s0-0-0 is a favorite on the fake server, and the song s0-0-1 is not.
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        peer.group()->add(makeSong(3));
        peer.group()->add(makeSong(1));
        peer.group()->add(missing);
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QTRY_COMPARE(group->queue()->rowCount(), 3);
        showModule(fixture, QStringLiteral("queue"));

        // A row shows its heart after the lookup. A song that nobody has shows none.
        const auto hearts = [&]() {
            QList<QQuickItem *> items = itemsNamed(window, QStringLiteral("queueFavoriteButton"));
            std::ranges::sort(items, [](QQuickItem *first, QQuickItem *second) {
                return first->mapToScene(QPointF()).y() < second->mapToScene(QPointF()).y();
            });
            return items;
        };
        QTRY_COMPARE(hearts().size(), 3);
        QTRY_VERIFY(hearts().at(0)->isVisible());
        QTRY_VERIFY(hearts().at(1)->isVisible());
        QTRY_VERIFY(hearts().at(0)->property("starred").toBool());
        QVERIFY(!hearts().at(1)->property("starred").toBool());
        QTest::qWait(300);
        QVERIFY(!hearts().at(2)->isVisible());

        // The heart of the bar writes to the own account only. The row follows.
        peer.group()->playItem(qobject_cast<GroupQueueModel *>(peer.group()->queue())->itemIdAt(1));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"), 15'000);
        QQuickItem *barHeart = nullptr;
        QTRY_VERIFY((barHeart = itemNamed(window, QStringLiteral("barFavoriteButton"))) != nullptr);
        QTRY_VERIFY(barHeart->isVisible());
        QVERIFY(!barHeart->property("starred").toBool());
        click(window, barHeart);
        QTRY_VERIFY(barHeart->property("starred").toBool());
        QTRY_VERIFY(hearts().at(1)->property("starred").toBool());
        QTRY_VERIFY(fixture.server.starredIds.contains(QStringLiteral("s0-0-1")));

        // The bar has no heart for the song that nobody has.
        peer.group()->playItem(qobject_cast<GroupQueueModel *>(peer.group()->queue())->itemIdAt(2));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.playback.controller()->queue()->currentSong().id, missing.id, 15'000);
        QTest::qWait(300);
        QQuickItem *heartOfMissing = itemNamed(window, QStringLiteral("barFavoriteButton"));
        QVERIFY(!heartOfMissing || !heartOfMissing->isVisible());
        group->leave();
    }

    /// The names in the queue and in the suggestions of a group link only for a song that the own library has.
    /// A song that the library does not have is plain text, and a click on it does nothing.
    void theNamesOfTheGroupQueueAndSuggestionsLinkOnlySongsOfTheLibrary()
    {
        UiFixture fixture(configFile("grouplinks"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        Song missing = makeSong(4);
        missing.id = QStringLiteral("s9-9-9"); // The server does not know this song.
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
        peer.group()->add(makeSong(1));
        peer.group()->add(missing);
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QTRY_COMPARE(group->queue()->rowCount(), 2);
        showModule(fixture, QStringLiteral("queue"));

        // The links of a row, ordered by the place of the row.
        const auto links = [&](const char *name) {
            QList<QQuickItem *> items = itemsNamed(window, QString::fromLatin1(name));
            // The compact and the wide layout of a row have the same name. Only one of them shows.
            items.removeIf([](const QQuickItem *item) { return !item->isVisible(); });
            std::ranges::sort(items, [](QQuickItem *first, QQuickItem *second) {
                return first->mapToScene(QPointF()).y() < second->mapToScene(QPointF()).y();
            });
            return items;
        };
        QTRY_COMPARE(links("queueTitleLink").size(), 2);
        QTRY_VERIFY(links("queueTitleLink").at(0)->property("linked").toBool());
        // The artist line of a row holds the name of the artist as its first name.
        const auto artistLinks = [&]() {
            QList<QQuickItem *> names;
            for (QQuickItem *line : links("queueArtistLink")) {
                names.append(itemNamed(line, QStringLiteral("nameLineFirst")));
            }
            return names;
        };
        QTRY_VERIFY(artistLinks().at(0)->property("linked").toBool());
        QTest::qWait(300);
        QVERIFY(!links("queueTitleLink").at(1)->property("linked").toBool());
        QVERIFY(!artistLinks().at(1)->property("linked").toBool());
        QVERIFY(!links("queueTitleLink").at(1)->property("activeFocusOnTab").toBool());

        // A click on the name of the song that nobody has opens no page.
        const int depth = window->property("pageStack").value<QObject *>()->property("depth").toInt();
        QQuickItem *plain = links("queueTitleLink").at(1);
        click(window, plain->childItems().constFirst());
        QTest::qWait(300);
        QCOMPARE(window->property("pageStack").value<QObject *>()->property("depth").toInt(), depth);

        // A suggestion of a member (mode 2) has the same rule. The member of the window suggests two songs.
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        group->suggest(makeSong(2));
        group->suggest(missing);
        QTRY_COMPARE(itemsNamed(window, QStringLiteral("suggestionRow")).size(), 2);
        QTRY_VERIFY(itemsNamed(window, QStringLiteral("suggestionTitleLink")).at(0)->property("linked").toBool()
                    || itemsNamed(window, QStringLiteral("suggestionTitleLink")).at(1)->property("linked").toBool());
        QTest::qWait(300);
        int linked = 0;
        for (QQuickItem *link : itemsNamed(window, QStringLiteral("suggestionTitleLink"))) {
            linked += link->property("linked").toBool();
        }
        QCOMPARE(linked, 1);
        group->leave();
    }

    void theLyricsFollowTheSongOfTheGroupAndAMemberCannotSeekWhenTheHostControls()
    {
        UiFixture fixture(configFile("lyrics"));
        // The song of the group is the song 1 of the helper: the lyrics of that song id.
        Testing::FakeNavidrome::FakeLyrics lyrics;
        lyrics.synced = true;
        for (int i = 0; i < 10; ++i) {
            lyrics.lines.append({1'000 * (i + 1), QStringLiteral("Group line %1").arg(i)});
        }
        fixture.server.lyrics.insert(QStringLiteral("s0-0-1"), lyrics);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        peer.group()->add(makeSong(1));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        GroupPlayback *group = fixture.playback.group();
        QTRY_COMPARE(group->queue()->rowCount(), 1);
        fixture.settings.setSidePanelModule(QStringLiteral("lyrics"));
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(700);

        peer.group()->playItem(qobject_cast<GroupQueueModel *>(peer.group()->queue())->itemIdAt(0));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"), 15'000);
        // The lyrics are the lyrics of the song of the group.
        QTRY_VERIFY(fixture.lyrics->hasLyrics());
        QVERIFY(fixture.lyrics->isSynced());
        QCOMPARE(fixture.lyrics->lines()->index(0, 0).data(Qt::UserRole + 1).toString(), QStringLiteral("Group line 0"));

        // Mode 1: the member controls the playback.
        QVERIFY(fixture.lyrics->canSeek());
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = itemNamed(fixture.window, QStringLiteral("lyricLine_4"))) != nullptr);

        // Mode 2: the host controls. The member cannot seek, and the click does nothing.
        peer.group()->setMode(GroupMode::HostControl);
        QTRY_VERIFY(!group->canControl());
        QVERIFY(!fixture.lyrics->canSeek());
        const qint64 positionBefore = fixture.playback.controller()->positionMs();
        fixture.lyrics->seekToLine(8);
        click(fixture.window, line);
        QTest::qWait(500);
        // The song plays on at its own pace: a seek to line 8 (9 s) would be far ahead of the position.
        QVERIFY(fixture.playback.controller()->positionMs() < positionBefore + 5'000);
        QVERIFY(fixture.playback.controller()->positionMs() < 9'000);
        group->leave();
    }

    void theQueueGoesThroughTheGroupAndTheModeForbidsTheChanges()
    {
        UiFixture fixture(configFile("queue"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("Evening"), QStringLiteral("Evening"), GroupMode::Equal));
        QVERIFY(peerJoins(fixture, peer, QStringLiteral("Sam")));
        for (int i = 1; i <= 3; ++i) {
            group->add(makeSong(i));
        }
        QTRY_COMPARE(fixture.playback.queue()->count(), 3);
        showModule(fixture, QStringLiteral("queue"));
        auto *list = itemNamed(window, QStringLiteral("queueList"));
        QVERIFY(list);
        // The list shows the queue of the group, with the name of the member who added a song.
        QCOMPARE(list->property("model").value<QObject *>(), group->queue());
        peer.group()->add(makeSong(4));
        QTRY_COMPARE(group->queue()->rowCount(), 4);
        save(window, QStringLiteral("side-queue-group"));

        // The move and the remove are commands of the group with the id of the item.
        const quint64 secondId = qobject_cast<GroupQueueModel *>(group->queue())->itemIdAt(1);
        bool moved = false;
        QVERIFY(QMetaObject::invokeMethod(list, "moveRow", Q_RETURN_ARG(bool, moved), Q_ARG(int, 1), Q_ARG(int, -1)));
        QVERIFY(moved);
        QTRY_COMPARE(qobject_cast<GroupQueueModel *>(group->queue())->itemIdAt(0), secondId);
        QTRY_COMPARE(fixture.playback.queue()->songAt(0).title, QStringLiteral("Song 2"));
        QVERIFY(QMetaObject::invokeMethod(list, "removeRow", Q_ARG(int, 0)));
        QTRY_COMPARE(group->queue()->rowCount(), 3);
        QTRY_COMPARE(peer.group()->queue()->rowCount(), 3);
        QCOMPARE(fixture.playback.queue()->count(), 3);

    }

    void aMemberCannotChangeTheQueueWhenTheHostControls()
    {
        UiFixture fixture(configFile("queuemember"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
        peer.group()->add(makeSong(1));
        peer.group()->add(makeSong(2));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QTRY_COMPARE(fixture.playback.queue()->count(), 2);
        showModule(fixture, QStringLiteral("queue"));
        auto *list = itemNamed(fixture.window, QStringLiteral("queueList"));
        QVERIFY(list);
        QVERIFY(!list->property("canEdit").toBool());
        // The keys that remove and move a row do nothing. Neither the queue of the group nor the copy in the player changes.
        list->forceActiveFocus();
        QTest::keyClick(fixture.window, Qt::Key_Down);
        QTest::keyClick(fixture.window, Qt::Key_Delete);
        QTest::keyClick(fixture.window, Qt::Key_Up, Qt::AltModifier);
        QTest::qWait(300);
        QCOMPARE(fixture.playback.queue()->count(), 2);
        QCOMPARE(fixture.playback.group()->queue()->rowCount(), 2);
        QCOMPARE(fixture.playback.queue()->songAt(0).title, QStringLiteral("Song 1"));
        QCOMPARE(peer.group()->queue()->rowCount(), 2);
    }

    void aMemberSeesItsSuggestionsAndCanWithdrawThem()
    {
        UiFixture fixture(configFile("memberslist"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        QSignalSpy suggested(group, &GroupPlayback::suggested);

        // "Add to queue" of a member in mode 2 becomes a suggestion, and the interface says so.
        fixture.playback.addSongToQueue(QVariant::fromValue(makeSong(5)));
        QCOMPARE(suggested.size(), 1);
        group->suggest(makeSong(6));
        QTRY_COMPARE(group->suggestionCount(), 2);
        QTRY_COMPARE(itemsNamed(window, QStringLiteral("suggestionRow")).size(), 2);
        auto shown = [&](const QString &name) {
            int count = 0;
            for (QQuickItem *item : itemsNamed(window, name)) {
                count += item->isVisible();
            }
            return count;
        };
        QCOMPARE(shown(QStringLiteral("withdrawButton")), 2);
        QCOMPARE(shown(QStringLiteral("acceptNextButton")), 0);
        QCOMPARE(shown(QStringLiteral("rejectButton")), 0);
        save(window, QStringLiteral("page-member-mode2"));
        for (QQuickItem *button : itemsNamed(window, QStringLiteral("withdrawButton"))) {
            if (button->isVisible()) {
                click(window, button);
                break;
            }
        }
        QTRY_COMPARE(group->suggestionCount(), 1);
        // A play of a member in mode 2 is refused.
        QSignalSpy refused(group, &GroupPlayback::commandRefused);
        fixture.playback.playSong(QVariant::fromValue(makeSong(1)));
        QCOMPARE(refused.size(), 1);
        QCOMPARE(refused.constFirst().constFirst().value<CommandResult>(), CommandResult::NotAllowed);
    }

    void theOverviewAndTheOffsetOfTheDevice()
    {
        UiFixture fixture(configFile("overview"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::Equal));
        QVERIFY(joinPeer(fixture, peer, QStringLiteral("Robin")));
        QQuickWindow *window = fixture.window;
        showModule(fixture, QStringLiteral("group"));
        QTRY_VERIFY(visible(window, "groupOverview"));
        QVERIFY(!visible(window, "groupOverviewEmpty"));
        QVERIFY(visible(window, "overviewMuteSwitch"));
        QVERIFY(visible(window, "latencyOffsetSpinBox"));
        save(window, QStringLiteral("side-group-member"));

        // The mute button mutes this device only.
        GroupPlayback *group = fixture.playback.group();
        click(window, itemNamed(window, QStringLiteral("overviewMuteSwitch")));
        QVERIFY(group->isMuted());

        // The offset goes to the settings and to the player of the member. A value out of range gives the limit.
        auto *spin = itemNamed(window, QStringLiteral("latencyOffsetSpinBox"));
        QVERIFY(spin);
        QCOMPARE(spin->property("from").toInt(), group->minLatencyOffsetMs());
        group->setLatencyOffsetMs(120);
        QCOMPARE(spin->property("value").toInt(), 120);
        group->setLatencyOffsetMs(100000);
        QCOMPARE(group->latencyOffsetMs(), group->maxLatencyOffsetMs());
        group->setLatencyOffsetMs(-40);
        const KConfigGroup stored(KSharedConfig::openConfig(configFile("overview"), KConfig::SimpleConfig), QStringLiteral("Group"));
        QCOMPARE(stored.readEntry("LatencyOffsetMs", 0), -40);
        // The stored value comes back at the next start.
        UiFixture again(configFile("overview"));
        QVERIFY(again.load());
        QCOMPARE(again.playback.group()->latencyOffsetMs(), -40);

        group->leave();
        QTRY_VERIFY(visible(window, "groupOverviewEmpty"));
        QVERIFY(!group->isMuted());
    }

    void theHostGetsAConfirmationWhenTheApplicationQuits()
    {
        UiFixture fixture(configFile("quit"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QSignalSpy requested(&fixture.playback, &Playback::quitConfirmationRequested);
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("Evening"), QStringLiteral("Evening"), GroupMode::Equal));
        fixture.playback.requestQuit();
        QCOMPARE(requested.size(), 1);
        QVERIFY(group->inGroup());
        auto *dialog = fixture.window->findChild<QObject *>(QStringLiteral("quitDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        save(fixture.window, QStringLiteral("quit-dialog"));
    }

    void aNarrowWindowKeepsThePageUsable()
    {
        UiFixture fixture(configFile("narrow"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QQuickWindow *window = fixture.window;
        GroupPlayback *group = fixture.playback.group();
        QVERIFY(group->host(QStringLiteral("An evening with a long name for the group"), QStringLiteral("An evening with a long name for the group"), GroupMode::HostControl));
        QVERIFY(peerJoins(fixture, peer, QStringLiteral("Sam with a long display name")));
        group->add(makeSong(1));
        peer.group()->suggest(makeSong(7));
        QTRY_COMPARE(group->suggestionCount(), 1);
        QVERIFY(openPage(window, QStringLiteral("GroupPage")));
        window->resize(window->minimumWidth(), 700);
        QTRY_COMPARE(window->width(), window->minimumWidth());
        QTRY_COMPARE(itemsNamed(window, QStringLiteral("suggestionRow")).size(), 1);
        save(window, QStringLiteral("page-narrow"));
        showModule(fixture, QStringLiteral("group"));
        save(window, QStringLiteral("side-group-narrow"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiGroup test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uigroup.moc"
