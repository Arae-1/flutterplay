// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the mini player with the real QML of the application, the fake server, and the offscreen platform.
#include "uifixture.h"

#include "flutterplay_desktop/src/notifier.cxxqt.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QAction>
#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Flutterplay;

namespace
{
QStringList g_warnings;
QtMessageHandler g_previousHandler = nullptr;

void collectWarnings(QtMsgType type, const QMessageLogContext &context, const QString &message)
{
    if (type == QtWarningMsg || type == QtCriticalMsg || type == QtFatalMsg) {
        g_warnings.append(message);
    }
    g_previousHandler(type, context, message);
}
} // namespace

class TestUiMiniPlayer : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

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

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static QQuickWindow *miniPlayer(QQuickWindow *window)
    {
        return window->findChild<QQuickWindow *>(QStringLiteral("miniPlayerWindow"));
    }

    static int miniPlayerWindows()
    {
        int count = 0;
        for (QWindow *window : QGuiApplication::allWindows()) {
            count += window->objectName() == QLatin1String("miniPlayerWindow");
        }
        return count;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static bool toggle(QQuickWindow *window)
    {
        return QMetaObject::invokeMethod(window, "toggleMiniPlayer");
    }

    /// A queue with the songs of the first album. The first song plays.
    static void playAlbum(UiFixture &fixture, int index = 0)
    {
        Testing::invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, index);
    }

    static Song currentSong(const QObject *controller)
    {
        return Testing::prop<QVariant>(controller, "currentSong").value<Song>();
    }

    static QString text(QQuickItem *item)
    {
        return item->property("text").toString();
    }

    static void save(const QImage &image, const QString &name)
    {
        const QString directory = qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(image.save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    static void shoot(QQuickWindow *window, const QString &name)
    {
        // Wait for the images and the animations.
        QTest::qWait(700);
        const QImage image = window->grabWindow();
        QVERIFY2(!image.isNull(), qPrintable(name));
        QCOMPARE(image.size(), window->size() * window->devicePixelRatio());
        save(image, name);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(qEnvironmentVariable("FLUTTERPLAY_ICON_THEME", QStringLiteral("breeze")));
        g_previousHandler = qInstallMessageHandler(collectWarnings);
    }

    void theWindowIsHiddenAtStartOpensOnceAndIsReused()
    {
        UiFixture fixture(configFile("once"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(mini);
        QVERIFY(!mini->isVisible());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerOpen"));
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerKeepOnTop"));

        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "miniPlayerOpen"));
        QCOMPARE(miniPlayer(fixture.window), mini);
        QCOMPARE(miniPlayerWindows(), 1);
        // The main window stays where it is.
        QVERIFY(fixture.window->isVisible());

        // The same action hides the window. It is made once.
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(!mini->isVisible());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerOpen"));
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QCOMPARE(miniPlayer(fixture.window), mini);
        QCOMPARE(miniPlayerWindows(), 1);
        QVERIFY(fixture.window->isVisible());
    }

    void theHeaderButtonShowsAndHidesTheWindow()
    {
        UiFixture fixture(configFile("button"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickItem *button = nullptr;
        QTRY_VERIFY((button = itemNamed(fixture.window, QStringLiteral("miniPlayerButton"))) != nullptr);
        QQuickWindow *mini = miniPlayer(fixture.window);

        click(fixture.window, button);
        QTRY_VERIFY(mini->isVisible());
        click(fixture.window, button);
        QTRY_VERIFY(!mini->isVisible());
    }

    void theTrayMenuAndTheShortcutShowAndHideTheWindow()
    {
        UiFixture fixture(configFile("trayshortcut"));
        QVERIFY(fixture.load());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(mini);

        fixture.triggerTrayMenu(QStringLiteral("miniPlayer"));
        QTRY_VERIFY(mini->isVisible());
        fixture.triggerTrayMenu(QStringLiteral("miniPlayer"));
        QTRY_VERIFY(!mini->isVisible());

        fixture.triggerGlobalShortcut(QStringLiteral("showMiniPlayer"));
        QTRY_VERIFY(mini->isVisible());
        fixture.triggerGlobalShortcut(QStringLiteral("showMiniPlayer"));
        QTRY_VERIFY(!mini->isVisible());
        QCOMPARE(miniPlayerWindows(), 1);
    }

    void aWindowThatWasOpenAtTheEndOpensAtTheNextStart()
    {
        const QString file = configFile("reopen");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(miniPlayer(fixture.window)->isVisible());
        }
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QTRY_VERIFY(miniPlayer(fixture.window)->isVisible());
            // A close by the user is stored: the next start has no mini player.
            miniPlayer(fixture.window)->close();
            QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerOpen"));
        }
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(!miniPlayer(fixture.window)->isVisible());
        }
    }

    void theWindowIsDetachedFromTheMainWindow()
    {
        UiFixture fixture(configFile("detached.rc"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(mini);
        // A transient window follows its parent: the window manager minimizes it with the parent.
        QVERIFY(!mini->transientParent());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "toggleMiniPlayer"));
        QTRY_VERIFY(mini->isVisible());
        QVERIFY(!mini->transientParent());
        // The window is a normal top-level window. It has no dialog or tool type that implies a parent link.
        QCOMPARE(mini->flags() & Qt::WindowType_Mask, Qt::Window);

        // The state of the mini player does not change when the main window is minimized.
        const QWindow::Visibility before = mini->visibility();
        fixture.window->showMinimized();
        QTRY_COMPARE(fixture.window->visibility(), QWindow::Minimized);
        QTest::qWait(200);
        QCOMPARE(mini->visibility(), before);
        QVERIFY(mini->isVisible());
        fixture.window->showNormal();
        QTRY_VERIFY(fixture.window->visibility() != QWindow::Minimized);
        QCOMPARE(mini->visibility(), before);
    }

    void theSettingsWindowKeepsItsTransientParent()
    {
        // Only the mini player is detached. The settings window is a dialog-like window of the main window.
        UiFixture fixture(configFile("settingsparent.rc"));
        QVERIFY(fixture.load());
        auto *settings = fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        QCOMPARE(settings->transientParent(), fixture.window);
    }

    void closingTheWindowOnlyHidesIt()
    {
        UiFixture fixture(configFile("close"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.activate());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());

        mini->close();
        QTRY_VERIFY(!mini->isVisible());
        QVERIFY(fixture.window->isVisible());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerOpen"));

        // It stays on the screen when the main window goes away.
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        fixture.window->hide();
        QVERIFY(mini->isVisible());
        // The shortcut and the tray menu still work with a hidden main window.
        fixture.triggerGlobalShortcut(QStringLiteral("showMiniPlayer"));
        QTRY_VERIFY(!mini->isVisible());
    }

    void theMiniPlayerCountsAsAnActiveWindow()
    {
        UiFixture fixture(configFile("activity"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.activate());
        const Rust::WindowActivity activity;
        QTRY_VERIFY(activity.isActive());
        QVERIFY(toggle(fixture.window));
        QQuickWindow *mini = miniPlayer(fixture.window);
        QTRY_VERIFY(mini->isVisible());

        // The focus goes to the mini player.
        mini->requestActivate();
        QTRY_COMPARE(QGuiApplication::focusWindow(), mini);
        QVERIFY(activity.isActive());
    }

    void keepOnTopSetsTheFlagAndIsStored()
    {
        const QString file = configFile("keepontop");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QQuickWindow *mini = miniPlayer(fixture.window);
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(mini->isVisible());
            QQuickItem *button = itemNamed(mini, QStringLiteral("keepOnTopButton"));
            QVERIFY(button);
            QVERIFY(button->isEnabled());
            QVERIFY(!(mini->flags() & Qt::WindowStaysOnTopHint));
            QVERIFY(!button->property("active").toBool());

            click(mini, button);
            QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "miniPlayerKeepOnTop"));
            QVERIFY(mini->flags() & Qt::WindowStaysOnTopHint);
            QVERIFY(button->property("active").toBool());
            QVERIFY(mini->isVisible());
            QCOMPARE(text(button), QStringLiteral("Keep on top"));

            click(mini, button);
            QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerKeepOnTop"));
            QVERIFY(!(mini->flags() & Qt::WindowStaysOnTopHint));
            click(mini, button);
            QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "miniPlayerKeepOnTop"));
        }
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(miniPlayer(fixture.window)->flags() & Qt::WindowStaysOnTopHint);
        }
    }

    void keepOnTopIsOffOnWayland()
    {
        UiFixture fixture(configFile("wayland"));
        Testing::setProp(fixture.settingsObject(), "miniPlayerKeepOnTop", true);
        QVERIFY(fixture.load());
        QQuickWindow *mini = miniPlayer(fixture.window);
        // The offscreen platform is not Wayland. The test sets the platform check of the window.
        QVERIFY(mini->property("keepOnTopAvailable").toBool());
        QVERIFY(mini->flags() & Qt::WindowStaysOnTopHint);
        QVERIFY(mini->setProperty("keepOnTopAvailable", false));
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());

        QQuickItem *button = itemNamed(mini, QStringLiteral("keepOnTopButton"));
        QQuickItem *row = itemNamed(mini, QStringLiteral("keepOnTopRow"));
        QVERIFY(button && row);
        QVERIFY(!button->isEnabled());
        QVERIFY(!button->property("active").toBool());
        QCOMPARE(row->property("hint").toString(), QStringLiteral("Not available on Wayland"));
        QVERIFY(!(mini->flags() & Qt::WindowStaysOnTopHint));

        // A click does nothing. The stored value stays.
        click(mini, button);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "miniPlayerKeepOnTop"));
        QVERIFY(!(mini->flags() & Qt::WindowStaysOnTopHint));

        QVERIFY(mini->setProperty("keepOnTopAvailable", true));
        QTRY_VERIFY(button->isEnabled());
        QVERIFY(mini->flags() & Qt::WindowStaysOnTopHint);
        QCOMPARE(row->property("hint").toString(), QStringLiteral("Keep on top"));
    }

    void theWidthIsStoredAndRestoredWithinTheLimits()
    {
        const QString file = configFile("width");
        int minimum = 0;
        int maximum = 0;
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QQuickWindow *mini = miniPlayer(fixture.window);
            minimum = mini->minimumWidth();
            maximum = mini->maximumWidth();
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(mini->isVisible());
            QCOMPARE(Testing::prop<int>(fixture.settingsObject(), "miniPlayerWidth"), 0);
            const int fixedHeight = mini->height();
            QCOMPARE(mini->minimumHeight(), fixedHeight);
            QCOMPARE(mini->maximumHeight(), fixedHeight);

            mini->resize(minimum + 100, fixedHeight);
            QTRY_COMPARE_WITH_TIMEOUT(Testing::prop<int>(fixture.settingsObject(), "miniPlayerWidth"), minimum + 100, 3000);
        }
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QQuickWindow *mini = miniPlayer(fixture.window);
            QCOMPARE(mini->width(), minimum + 100);
            QVERIFY(maximum >= 600 - 40);
            // A stored width outside the limits gives the nearest limit.
            Testing::setProp(fixture.settingsObject(), "miniPlayerWidth", 5000);
            QCOMPARE(mini->width(), maximum);
            Testing::setProp(fixture.settingsObject(), "miniPlayerWidth", 50);
            QCOMPARE(mini->width(), minimum);
        }
    }

    void thePositionIsStoredWhereThePlatformAllowsIt()
    {
        const QString file = configFile("position");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QQuickWindow *mini = miniPlayer(fixture.window);
            // The offscreen platform is not X11, so the window does not store a position.
            QVERIFY(!mini->property("positionRemembered").toBool());
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(mini->isVisible());
            mini->setPosition(30, 40);
            QTest::qWait(700);
            QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "miniPlayerHasPosition"));

            // The test sets the platform check. Now a move is stored.
            QVERIFY(mini->setProperty("positionRemembered", true));
            mini->setPosition(60, 80);
            QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<bool>(fixture.settingsObject(), "miniPlayerHasPosition"), 3000);
            QCOMPARE(Testing::prop<QPoint>(fixture.settingsObject(), "miniPlayerPosition"), QPoint(60, 80));
            mini->close(); // The next start has no open window.
        }
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QQuickWindow *mini = miniPlayer(fixture.window);
            QVERIFY(mini->setProperty("positionRemembered", true));
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(mini->isVisible());
            QCOMPARE(mini->position(), QPoint(60, 80));

            // A position outside every screen is not used.
            mini->close();
            Testing::setProp(fixture.settingsObject(), "miniPlayerPosition", QPoint(90'000, 90'000));
            mini->setPosition(10, 20);
            QVERIFY(toggle(fixture.window));
            QTRY_VERIFY(mini->isVisible());
            QCOMPARE(mini->position(), QPoint(10, 20));
        }
    }

    void theControlsReachTheController()
    {
        UiFixture fixture(configFile("controls"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QObject *controller = fixture.controllerObject();

        QQuickItem *previous = itemNamed(mini, QStringLiteral("previousButton"));
        QQuickItem *playPause = itemNamed(mini, QStringLiteral("playPauseButton"));
        QQuickItem *next = itemNamed(mini, QStringLiteral("nextButton"));
        QQuickItem *heart = itemNamed(mini, QStringLiteral("miniFavoriteButton"));
        QQuickItem *title = itemNamed(mini, QStringLiteral("miniTitle"));
        QQuickItem *artist = itemNamed(mini, QStringLiteral("miniArtist"));
        QVERIFY(previous && playPause && next && heart && title && artist);

        // Nothing plays: the controls are off and the text is empty.
        QVERIFY(!previous->isEnabled());
        QVERIFY(!playPause->isEnabled());
        QVERIFY(!next->isEnabled());
        QVERIFY(!heart->isVisible());
        QVERIFY(text(title).isEmpty());
        QVERIFY(text(artist).isEmpty());

        playAlbum(fixture);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<bool>(controller, "playing"), 15'000);
        QTRY_VERIFY(playPause->isEnabled());
        QVERIFY(next->isEnabled());
        QVERIFY(previous->isEnabled());
        QCOMPARE(text(title), currentSong(controller).title);
        QCOMPARE(text(artist), currentSong(controller).artistName);
        QVERIFY(!text(title).isEmpty());
        QVERIFY(heart->isVisible());

        click(mini, playPause);
        QVERIFY(!Testing::prop<bool>(controller, "playing"));
        QCOMPARE(text(playPause), QStringLiteral("Play"));
        click(mini, playPause);
        QVERIFY(Testing::prop<bool>(controller, "playing"));
        QCOMPARE(text(playPause), QStringLiteral("Pause"));

        const int first = Testing::prop<int>(fixture.queueObject(), "currentIndex");
        click(mini, next);
        QCOMPARE(Testing::prop<int>(fixture.queueObject(), "currentIndex"), first + 1);
        QTRY_COMPARE(text(title), currentSong(controller).title);
        click(mini, previous);
        QTRY_COMPARE(Testing::prop<int>(fixture.queueObject(), "currentIndex"), first);
        QTRY_COMPARE(text(title), currentSong(controller).title);

        // The seek slider shows the logical position of the controller, like the bar of the main window.
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<int>(controller, "positionMs") > 600, 15'000);
        auto sliders = itemNamed(mini, QStringLiteral("miniSeekBar"))->findChildren<QQuickItem *>();
        QQuickItem *slider = nullptr;
        for (QQuickItem *candidate : std::as_const(sliders)) {
            if (candidate->metaObject()->indexOfProperty("pressed") >= 0 && candidate->metaObject()->indexOfProperty("position") >= 0) {
                slider = candidate;
            }
        }
        QVERIFY(slider);
        QTRY_VERIFY(slider->property("value").toInt() > 0);
        QCOMPARE(slider->property("to").toInt(), Testing::prop<int>(controller, "durationMs"));
        // A click at a tenth of the slider seeks to about 20 s. The fake songs are 200 s long, but the audio file has 30 s only,
        // so the position must be inside the file.
        const int before = Testing::prop<int>(controller, "positionMs");
        const QPoint tenth = slider->mapToScene(QPointF(slider->width() / 10, slider->height() / 2)).toPoint();
        QTest::mouseClick(mini, Qt::LeftButton, Qt::NoModifier, tenth);
        const int target = Testing::prop<int>(controller, "durationMs") / 10;
        QVERIFY2(qAbs(Testing::prop<int>(controller, "positionMs") - target) < Testing::prop<int>(controller, "durationMs") / 20, qPrintable(QString::number(Testing::prop<int>(controller, "positionMs"))));
        QVERIFY(Testing::prop<int>(controller, "positionMs") > before);

        // The heart of the song marks it as a favorite on the server.
        const QString songId = currentSong(controller).id;
        const bool wasStarred = fixture.server.starredIds.contains(songId);
        click(mini, heart);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.server.starredIds.contains(songId) != wasStarred, 15'000);

        // The queue ends: the controls are off again and the text is empty.
        Testing::invoke(fixture.queueObject(), "clear");
        QTRY_VERIFY(!playPause->isEnabled());
        QVERIFY(!previous->isEnabled());
        QVERIFY(!next->isEnabled());
        QVERIFY(!heart->isVisible());
        QVERIFY(text(title).isEmpty());
        QVERIFY(text(artist).isEmpty());
    }

    /// The Stop button of the bar ends the playback and goes back to the start of the song. The queue stays. The mini player has no Stop button.
    void theStopButtonEndsThePlaybackAndKeepsTheQueue()
    {
        UiFixture fixture(configFile("stopbutton"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QObject *controller = fixture.controllerObject();
        QQuickItem *stop = itemNamed(fixture.window, QStringLiteral("stopButton"));
        QQuickItem *playPause = itemNamed(fixture.window, QStringLiteral("playPauseButton"));
        QVERIFY(stop && playPause);
        QCOMPARE(text(stop), QStringLiteral("Stop"));
        QVERIFY(!stop->isEnabled());

        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QQuickItem *miniStop = itemNamed(mini, QStringLiteral("stopButton"));
        QVERIFY(!miniStop || !miniStop->isVisible());

        playAlbum(fixture);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<bool>(controller, "playing"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<int>(controller, "positionMs") > 600, 15'000);
        QTRY_VERIFY(stop->isEnabled());
        const int count = Testing::prop<int>(fixture.queueObject(), "count");
        const int current = Testing::prop<int>(fixture.queueObject(), "currentIndex");

        click(fixture.window, stop);
        QTRY_VERIFY(!Testing::prop<bool>(controller, "playing"));
        QTRY_COMPARE(Testing::prop<int>(controller, "positionMs"), 0);
        QVERIFY(Testing::prop<bool>(controller, "hasSong"));
        QCOMPARE(Testing::prop<int>(fixture.queueObject(), "count"), count);
        QCOMPARE(Testing::prop<int>(fixture.queueObject(), "currentIndex"), current);
        QCOMPARE(text(playPause), QStringLiteral("Play"));
        QTRY_VERIFY(!stop->isEnabled());

        // Play starts the same song again.
        click(fixture.window, playPause);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<bool>(controller, "playing"), 15'000);
        QCOMPARE(Testing::prop<int>(fixture.queueObject(), "currentIndex"), current);
    }

    /// The names of the mini player are links. A click opens the page in the main window.
    void theNamesOfTheMiniPlayerOpenPagesOfTheMainWindow()
    {
        UiFixture fixture(configFile("links"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        playAlbum(fixture);
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = itemNamed(mini, QStringLiteral("miniArtist"))) != nullptr);
        QTRY_VERIFY(artist->property("linked").toBool());
        QQuickItem *title = itemNamed(mini, QStringLiteral("miniTitle"));
        QVERIFY(title && title->property("linked").toBool());
        QObject *stack = fixture.window->property("pageStack").value<QObject *>();
        QCOMPARE(stack->property("depth").toInt(), 1);

        click(mini, artist->childItems().constFirst());
        QTRY_COMPARE(stack->property("depth").toInt(), 2);
        QCOMPARE(stack->property("currentItem").value<QObject *>()->property("artistId").toString(), QStringLiteral("ar0"));

        click(mini, title->childItems().constFirst());
        QTRY_COMPARE(stack->property("depth").toInt(), 3);
        QCOMPARE(stack->property("currentItem").value<QObject *>()->property("albumId").toString(), QStringLiteral("al0-0"));
    }

    void aDoubleClickOnTheCoverOrTheTextShowsTheMainWindow()
    {
        UiFixture fixture(configFile("doubleclick"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        playAlbum(fixture);
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QTRY_VERIFY(!text(itemNamed(mini, QStringLiteral("miniTitle"))).isEmpty());

        const auto doubleClick = [mini](QQuickItem *item) {
            const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
            QTest::mouseClick(mini, Qt::LeftButton, Qt::NoModifier, point);
            QTest::mouseDClick(mini, Qt::LeftButton, Qt::NoModifier, point);
        };

        fixture.window->hide();
        QVERIFY(!fixture.window->isVisible());
        doubleClick(itemNamed(mini, QStringLiteral("miniTitle")));
        QTRY_VERIFY(fixture.window->isVisible());

        fixture.window->showMinimized();
        QCOMPARE(fixture.window->visibility(), QWindow::Minimized);
        QQuickItem *cover = nullptr;
        for (QQuickItem *item : itemsBelow(mini->contentItem())) {
            if (item->metaObject()->indexOfProperty("coverArtId") >= 0) {
                cover = item;
                break;
            }
        }
        QVERIFY(cover);
        doubleClick(cover);
        QTRY_VERIFY(fixture.window->visibility() != QWindow::Minimized);
        QVERIFY(mini->isVisible());
    }

    void noWarningsWhileTheWindowShowsAndChanges()
    {
        UiFixture fixture(configFile("warnings"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        g_warnings.clear();
        QQuickWindow *mini = miniPlayer(fixture.window);
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        playAlbum(fixture);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<int>(fixture.controllerObject(), "positionMs") > 300, 15'000);
        Testing::invoke(fixture.controllerObject(), "next");
        mini->resize(mini->maximumWidth(), mini->height());
        QTest::qWait(300);
        mini->close();
        QVERIFY(toggle(fixture.window));
        Testing::invoke(fixture.queueObject(), "clear");
        QTest::qWait(300);
        QVERIFY2(g_warnings.isEmpty(), qPrintable(g_warnings.join(QLatin1Char('\n'))));
    }

    void rendersTheWindow()
    {
        UiFixture fixture(configFile("render"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *mini = miniPlayer(fixture.window);
        QQuickItem *title = nullptr;
        const int height = mini->height();
        QVERIFY(toggle(fixture.window));
        QTRY_VERIFY(mini->isVisible());
        QTRY_VERIFY((title = itemNamed(mini, QStringLiteral("miniTitle"))) != nullptr);
        QVERIFY(height > 0);

        // The empty queue: no placeholder text, a neutral cover icon, and controls that are off.
        for (int width : {300, 360, 600}) {
            mini->resize(width, height);
            shoot(mini, QStringLiteral("MiniEmpty%1").arg(width));
        }

        playAlbum(fixture);
        QTRY_VERIFY_WITH_TIMEOUT(Testing::prop<int>(fixture.controllerObject(), "positionMs") > 600, 15'000);
        Testing::invoke(fixture.annotationsObject(), "setStarred", Testing::invokeR<QVariant>(fixture.queueObject(), "item", Testing::prop<int>(fixture.queueObject(), "currentIndex")), true);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.server.starredIds.contains(currentSong(fixture.controllerObject()).id), 15'000);
        const QString shortTitle = text(title);
        const QString shortArtist = text(itemNamed(mini, QStringLiteral("miniArtist")));
        for (int width : {300, 360, 600}) {
            mini->resize(width, height);
            shoot(mini, QStringLiteral("MiniShortTitle%1").arg(width));
        }

        // A very long title and a very long artist scroll in the box. The buttons stay where they are.
        QQuickItem *artist = itemNamed(mini, QStringLiteral("miniArtist"));
        QVERIFY(title->setProperty("text", QStringLiteral("A very long title that does not fit in the box of the text of the mini player")));
        QVERIFY(artist->setProperty("text", QStringLiteral("An artist with a name that is much too long for the window")));
        for (int width : {300, 360, 600}) {
            mini->resize(width, height);
            shoot(mini, QStringLiteral("MiniLongTitle%1").arg(width));
        }
        QVERIFY(title->setProperty("text", shortTitle));
        QVERIFY(artist->setProperty("text", shortArtist));

        // Keep on top is on.
        mini->resize(360, height);
        click(mini, itemNamed(mini, QStringLiteral("keepOnTopButton")));
        shoot(mini, QStringLiteral("MiniKeepOnTop360"));
        click(mini, itemNamed(mini, QStringLiteral("keepOnTopButton")));

        // Keep on top is not available (Wayland).
        QVERIFY(mini->setProperty("keepOnTopAvailable", false));
        shoot(mini, QStringLiteral("MiniNoKeepOnTop360"));
        QVERIFY(mini->setProperty("keepOnTopAvailable", true));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiMiniPlayer test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiminiplayer.moc"
