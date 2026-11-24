// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the sleep timer in the user interface: the submenu in PlaybackModeButton, the custom dialog, the badge, the tooltip, and group states.
// The tests use the real QML of the application with the fake server and the fake discovery, on the offscreen platform. No test uses a real server.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "group/groupplayback.h"
#include "group/sessionstate.h"
#else
#include "groupdevice.h"
#include "ui/shim/groupmode.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQmlExpression>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::EnumArg;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;

namespace
{
#if ARAEPLAY_UI_RUST
using SleepMode = SleepTimerEnums::Mode;
constexpr SleepMode kSleepOff = SleepTimerEnums::Off;
constexpr SleepMode kSleepTime = SleepTimerEnums::Time;
constexpr SleepMode kSleepEndOfSong = SleepTimerEnums::EndOfSong;
constexpr SleepMode kSleepEndOfAlbum = SleepTimerEnums::EndOfAlbum;
constexpr SleepMode kSleepEndOfQueue = SleepTimerEnums::EndOfQueue;
constexpr int kDefaultSleepTimerMinutes = 30;

/// A second device in the same process for the group availability tests.
struct Peer {
    Peer(const QTemporaryDir &directory, Testing::FakeNavidrome &server)
        : device(server, credentials)
    {
        Q_UNUSED(directory)
    }

    bool start()
    {
        return device.waitReady();
    }

    Testing::CppDevice::GroupProxy *group()
    {
        return device.group();
    }

    Testing::MemoryCredentialStore credentials;
    Testing::CppDevice device;
};

/// The port of the group of the peer. The port is no property and no invokable method, so QML cannot read it.
quint16 cppOnlyGroupPort(Peer &peer)
{
    return peer.group()->port();
}
#else
using SleepMode = SleepTimer::Mode;
constexpr SleepMode kSleepOff = SleepTimer::Off;
constexpr SleepMode kSleepTime = SleepTimer::Time;
constexpr SleepMode kSleepEndOfSong = SleepTimer::EndOfSong;
constexpr SleepMode kSleepEndOfAlbum = SleepTimer::EndOfAlbum;
constexpr SleepMode kSleepEndOfQueue = SleepTimer::EndOfQueue;
constexpr int kDefaultSleepTimerMinutes = SleepTimer::kDefaultMinutes;

/// A second device in the same process for the group availability tests.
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

/// The port of the group of the peer. The port is no property and no invokable method, so QML cannot read it.
quint16 cppOnlyGroupPort(Peer &peer)
{
    return peer.group()->port();
}
#endif
} // namespace

class TestUiSleepTimer : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_peerDirectory;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    static QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
    {
        const QJSValue find = engine.evaluate(QStringLiteral(
            "(function(menu, name) {"
            "  for (var i = 0; i < menu.count; ++i) {"
            "    var item = menu.itemAt(i);"
            "    if (item && item.objectName === name) { return item; }"
            "  }"
            "  return null;"
            "})"));
        return find.call({engine.newQObject(menu), name}).toQObject();
    }

    static QString toolTipText(QObject *item)
    {
        QQmlExpression expr(qmlContext(item), item, QStringLiteral("QQC2.ToolTip.text"));
        return expr.evaluate().toString();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        QVERIFY(m_config.isValid());
        QVERIFY(m_peerDirectory.isValid());
    }

    void presetsBadgeTooltipAndCancel()
    {
        UiFixture fixture(configFile("presets"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        auto *sleepMenu = modeButton->findChild<QObject *>(QStringLiteral("sleepTimerMenu"));
        QVERIFY(sleepMenu);
        auto *badge = modeButton->findChild<QQuickItem *>(QStringLiteral("sleepTimerBadge"));
        auto *badgeText = modeButton->findChild<QQuickItem *>(QStringLiteral("sleepTimerBadgeText"));
        QVERIFY(badge);
        QVERIFY(badgeText);

        QObject *cancelItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerCancelItem"));
        QObject *customItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerCustomItem"));
        QVERIFY(cancelItem);
        QVERIFY(customItem);
        QVERIFY(!cancelItem->property("enabled").toBool());
        QVERIFY(customItem->property("enabled").toBool());

        for (const int minutes : {5, 10, 15, 30, 45, 60}) {
            QObject *item = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerMinutes%1").arg(minutes));
            QVERIFY2(item != nullptr, qPrintable(QStringLiteral("missing preset %1").arg(minutes)));
            QVERIFY(item->property("enabled").toBool());
        }

        // Initial state: no badge, plain tooltip.
        QVERIFY(!badge->isVisible());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode"));

        // Start the 15-minute preset.
        QObject *item15 = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerMinutes15"));
        QVERIFY(QMetaObject::invokeMethod(item15, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepTime);
        QVERIFY(prop<bool>(fixture.sleepTimerObject(), "active"));
        QCOMPARE(prop<int>(fixture.sleepTimerObject(), "lastMinutes"), 15);

        QTRY_VERIFY(badge->isVisible());
        QVERIFY(badgeText->isVisible());
        QCOMPARE(badgeText->property("text").toString(), QStringLiteral("15m"));
        QVERIFY(cancelItem->property("enabled").toBool());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode\n") + prop<QString>(fixture.sleepTimerObject(), "statusText"));

        // Cancel from the menu.
        QVERIFY(QMetaObject::invokeMethod(cancelItem, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepOff);
        QTRY_VERIFY(!badge->isVisible());
        QVERIFY(!cancelItem->property("enabled").toBool());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode"));
    }

    void customDialogStartsTimerWithEnteredMinutes()
    {
        UiFixture fixture(configFile("dialog"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        auto *sleepMenu = modeButton->findChild<QObject *>(QStringLiteral("sleepTimerMenu"));
        QVERIFY(sleepMenu);
        QObject *customItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerCustomItem"));
        QVERIFY(customItem);
        auto *dialog = modeButton->findChild<QObject *>(QStringLiteral("sleepTimerDialog"));
        QVERIFY(dialog);

        QVERIFY(QMetaObject::invokeMethod(customItem, "triggered"));
        QTRY_VERIFY(dialog->property("opened").toBool());

        auto *minutesBox = dialog->findChild<QQuickItem *>(QStringLiteral("sleepTimerMinutesBox"));
        QVERIFY(minutesBox);
        QCOMPARE(minutesBox->property("value").toInt(), kDefaultSleepTimerMinutes);
        minutesBox->setProperty("value", 42);

        auto *startAction = dialog->findChild<QObject *>(QStringLiteral("sleepTimerStartAction"));
        QVERIFY(startAction);
        QVERIFY(QMetaObject::invokeMethod(startAction, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepTime);
        QCOMPARE(prop<int>(fixture.sleepTimerObject(), "lastMinutes"), 42);
        auto *badgeText = modeButton->findChild<QQuickItem *>(QStringLiteral("sleepTimerBadgeText"));
        QTRY_COMPARE(badgeText->property("text").toString(), QStringLiteral("42m"));

        // Reopen the dialog: it starts at lastMinutes (42), and Return accepts it.
        invoke(fixture.sleepTimerObject(), "cancel");
        QVERIFY(QMetaObject::invokeMethod(customItem, "triggered"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QCOMPARE(minutesBox->property("value").toInt(), 42);
        minutesBox->setProperty("value", 12);
        minutesBox->forceActiveFocus();
        QTRY_VERIFY(minutesBox->hasActiveFocus());
        QTest::keyClick(fixture.window, Qt::Key_Return);
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepTime);
        QCOMPARE(prop<int>(fixture.sleepTimerObject(), "lastMinutes"), 12);
    }

    void endModesShowIconBadgeTooltipAndToggle()
    {
        UiFixture fixture(configFile("endmodes"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        auto *sleepMenu = modeButton->findChild<QObject *>(QStringLiteral("sleepTimerMenu"));
        QVERIFY(sleepMenu);
        auto *badge = modeButton->findChild<QQuickItem *>(QStringLiteral("sleepTimerBadge"));
        auto *badgeText = modeButton->findChild<QQuickItem *>(QStringLiteral("sleepTimerBadgeText"));

        QObject *songItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerSongItem"));
        QObject *albumItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerAlbumItem"));
        QObject *queueItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerQueueItem"));
        QVERIFY(songItem && albumItem && queueItem);

        // End of song: badge visible without text, item checked.
        QVERIFY(QMetaObject::invokeMethod(songItem, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepEndOfSong);
        QTRY_VERIFY(badge->isVisible());
        QVERIFY(!badgeText->isVisible());
        QVERIFY(songItem->property("checked").toBool());
        QVERIFY(!albumItem->property("checked").toBool());
        QVERIFY(!queueItem->property("checked").toBool());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode\nSleep timer: stops at the end of the song"));

        // Triggering the active end item cancels the timer.
        QVERIFY(QMetaObject::invokeMethod(songItem, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepOff);
        QVERIFY(!songItem->property("checked").toBool());
        QTRY_VERIFY(!badge->isVisible());

        // End of album.
        QVERIFY(QMetaObject::invokeMethod(albumItem, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepEndOfAlbum);
        QVERIFY(albumItem->property("checked").toBool());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode\nSleep timer: stops at the end of the album"));

        // Switching to End of queue updates the check marks and tooltip.
        QVERIFY(QMetaObject::invokeMethod(queueItem, "triggered"));
        QCOMPARE(prop<SleepMode>(fixture.sleepTimerObject(), "mode"), kSleepEndOfQueue);
        QVERIFY(!albumItem->property("checked").toBool());
        QVERIFY(queueItem->property("checked").toBool());
        QCOMPARE(toolTipText(modeButton), QStringLiteral("Playback mode\nSleep timer: stops at the end of the queue"));
    }

    void groupAvailabilityDisablesMenuItems()
    {
        UiFixture fixture(configFile("group"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        auto *sleepMenu = modeButton->findChild<QObject *>(QStringLiteral("sleepTimerMenu"));
        QObject *item5 = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerMinutes5"));
        QObject *customItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerCustomItem"));
        QObject *songItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerSongItem"));
        QObject *albumItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerAlbumItem"));
        QObject *queueItem = menuItemNamed(fixture.engine, sleepMenu, QStringLiteral("sleepTimerQueueItem"));

        // Host in Equal mode: time items stay enabled, end items are disabled.
        QVERIFY(invokeR<bool>(child(fixture.playbackObject(), "group"), "host", QStringLiteral("Room"), QStringLiteral("Host"), EnumArg{groupModeTypeName, GroupMode::Equal}));
        QTRY_VERIFY(!prop<bool>(fixture.sleepTimerObject(), "endAvailable"));
        QVERIFY(prop<bool>(fixture.sleepTimerObject(), "timeAvailable"));
        QVERIFY(item5->property("enabled").toBool());
        QVERIFY(customItem->property("enabled").toBool());
        QVERIFY(!songItem->property("enabled").toBool());
        QVERIFY(!albumItem->property("enabled").toBool());
        QVERIFY(!queueItem->property("enabled").toBool());

        invoke(child(fixture.playbackObject(), "group"), "leave");
        QTRY_VERIFY(!prop<bool>(child(fixture.playbackObject(), "group"), "inGroup"));
        QVERIFY(songItem->property("enabled").toBool());

        // Join a HostControl group as a member: all timer items are disabled.
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.group()->host(QStringLiteral("PeerRoom"), QStringLiteral("Host"), GroupMode::HostControl));
        invoke(child(fixture.playbackObject(), "group"), "join", QStringLiteral("127.0.0.1"), cppOnlyGroupPort(peer), peer.group()->joinKey(), QStringLiteral("Guest"));
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(child(fixture.playbackObject(), "group"), "inGroup"), 15'000);
        QTRY_VERIFY(!prop<bool>(fixture.sleepTimerObject(), "timeAvailable"));
        QVERIFY(!prop<bool>(fixture.sleepTimerObject(), "endAvailable"));
        QVERIFY(!item5->property("enabled").toBool());
        QVERIFY(!customItem->property("enabled").toBool());
        QVERIFY(!songItem->property("enabled").toBool());
        QVERIFY(!albumItem->property("enabled").toBool());
        QVERIFY(!queueItem->property("enabled").toBool());

        // Switch the group to Equal: time items turn on, end items stay off.
        peer.group()->setMode(GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.sleepTimerObject(), "timeAvailable"), 10'000);
        QVERIFY(item5->property("enabled").toBool());
        QVERIFY(customItem->property("enabled").toBool());
        QVERIFY(!songItem->property("enabled").toBool());
        QVERIFY(!albumItem->property("enabled").toBool());
        QVERIFY(!queueItem->property("enabled").toBool());
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSleepTimer test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uisleeptimer.moc"
