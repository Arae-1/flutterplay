// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of configurable shortcuts in the settings window and the main window.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;

class TestUiShortcuts : public QObject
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

    static QQuickWindow *settingsWindow(QQuickWindow *window)
    {
        return window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
    }

    static bool openSettings(QQuickWindow *window, const QString &category)
    {
        return QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, category));
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        scrollToItem(window, item);
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static QObject *currentPage(QQuickWindow *settings)
    {
        return settings->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
    }

    static void scrollToItem(QQuickWindow *window, QQuickItem *item)
    {
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QObject *page = pageStack ? pageStack->property("currentItem").value<QObject *>() : nullptr;
        auto *flickable = page ? page->property("flickable").value<QQuickItem *>() : nullptr;
        if (!flickable) {
            return;
        }
        const QPointF itemPos = item->mapToItem(flickable->property("contentItem").value<QQuickItem *>(), QPointF(0, 0));
        const qreal viewHeight = flickable->height();
        const qreal contentHeight = flickable->property("contentHeight").toReal();
        const qreal currentY = flickable->property("contentY").toReal();
        if (itemPos.y() < currentY || itemPos.y() + item->height() > currentY + viewHeight) {
            const qreal targetY = qBound<qreal>(0.0, itemPos.y() - viewHeight / 2.0, qMax<qreal>(0.0, contentHeight - viewHeight));
            flickable->setProperty("contentY", targetY);
        }
    }

    static void confirmReset(QQuickWindow *settings)
    {
        QObject *page = currentPage(settings);
        QVERIFY(page);
        auto *dialog = page->findChild<QObject *>(QStringLiteral("resetDialog"));
        QVERIFY(dialog);
        auto *confirm = dialog->findChild<QObject *>(QStringLiteral("resetConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void shortcutsCategoryCapturesResolvesConflictsClearsAndResets()
    {
        UiFixture fixture(configFile("capture"));
        QVERIFY(fixture.load());
        // The shortcuts category works without a server.
        QVERIFY(openSettings(fixture.window, QStringLiteral("shortcuts")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QVERIFY(settings);
        settings->requestActivate();
        QTRY_VERIFY(settings->isActive());
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("shortcuts"));

        QQuickItem *notice = nullptr;
        QTRY_VERIFY((notice = itemNamed(settings, QStringLiteral("globalShortcutsUnavailableNotice"))) != nullptr);
        QVERIFY(!notice->isVisible());

        QQuickItem *focusButton = nullptr;
        QQuickItem *homeButton = nullptr;
        QQuickItem *globalPlayButton = nullptr;
        QTRY_VERIFY((focusButton = itemNamed(settings, QStringLiteral("appShortcutButton_focusSearch"))) != nullptr);
        QTRY_VERIFY((homeButton = itemNamed(settings, QStringLiteral("appShortcutButton_home"))) != nullptr);
        QTRY_VERIFY((globalPlayButton = itemNamed(settings, QStringLiteral("globalShortcutButton_playPause"))) != nullptr);
        QCOMPARE(focusButton->property("text").toString(), QStringLiteral("Ctrl+F"));
        QCOMPARE(globalPlayButton->property("text").toString(), QStringLiteral("None"));
        QVERIFY(globalPlayButton->isEnabled());

        // Escape cancels capture without closing the settings window.
        click(settings, focusButton);
        QTRY_VERIFY(focusButton->property("capturing").toBool());
        QCOMPARE(focusButton->property("text").toString(), QStringLiteral("Press keys…"));
        QTest::keyClick(settings, Qt::Key_Escape);
        QTRY_VERIFY(!focusButton->property("capturing").toBool());
        QVERIFY(settings->isVisible());
        QCOMPARE(focusButton->property("text").toString(), QStringLiteral("Ctrl+F"));

        // Bare modifier keys do not finish capture; key + modifier assigns the shortcut.
        click(settings, focusButton);
        QTRY_VERIFY(focusButton->property("capturing").toBool());
        QTest::keyClick(settings, Qt::Key_Shift, Qt::ShiftModifier);
        QVERIFY(focusButton->property("capturing").toBool());
        QTest::keyClick(settings, Qt::Key_K, Qt::ControlModifier);
        QTRY_VERIFY(!focusButton->property("capturing").toBool());
        QCOMPARE(fixture.appShortcuts.focusSearch(), QStringLiteral("Ctrl+K"));
        QTRY_COMPARE(focusButton->property("text").toString(), QStringLiteral("Ctrl+K"));

        // Assigning the same sequence to another in-app action clears the conflict.
        click(settings, homeButton);
        QTRY_VERIFY(homeButton->property("capturing").toBool());
        QTest::keyClick(settings, Qt::Key_K, Qt::ControlModifier);
        QCOMPARE(fixture.appShortcuts.home(), QStringLiteral("Ctrl+K"));
        QCOMPARE(fixture.appShortcuts.focusSearch(), QString());
        QTRY_COMPARE(focusButton->property("text").toString(), QStringLiteral("None"));

        // Clear button clears home; per-row reset restores focusSearch to Ctrl+F.
        QQuickItem *homeClear = itemNamed(settings, QStringLiteral("appShortcutClear_home"));
        QQuickItem *focusReset = itemNamed(settings, QStringLiteral("appShortcutReset_focusSearch"));
        QVERIFY(homeClear && focusReset);
        click(settings, homeClear);
        QCOMPARE(fixture.appShortcuts.home(), QString());
        click(settings, focusReset);
        QCOMPARE(fixture.appShortcuts.focusSearch(), QStringLiteral("Ctrl+F"));

        // Capture a global shortcut and verify external change notification.
        click(settings, globalPlayButton);
        QTRY_VERIFY(globalPlayButton->property("capturing").toBool());
        QTest::keyClick(settings, Qt::Key_P, Qt::MetaModifier);
        QCOMPARE(fixture.shortcuts->sequence(QStringLiteral("playPause")), QStringLiteral("Meta+P"));
        QTRY_COMPARE(globalPlayButton->property("text").toString(), QStringLiteral("Meta+P"));

        fixture.shortcutRegistry->simulateShortcutChanged(fixture.shortcuts->action(QStringLiteral("playPause")), QKeySequence(QStringLiteral("Meta+O")));
        QTRY_COMPARE(globalPlayButton->property("text").toString(), QStringLiteral("Meta+O"));

        // Reset to defaults restores all application shortcuts and clears global shortcuts.
        confirmReset(settings);
        QCOMPARE(fixture.appShortcuts.home(), QStringLiteral("Alt+Home"));
        QCOMPARE(fixture.appShortcuts.focusSearch(), QStringLiteral("Ctrl+F"));
        QCOMPARE(fixture.shortcuts->sequence(QStringLiteral("playPause")), QString());
        QTRY_COMPARE(globalPlayButton->property("text").toString(), QStringLiteral("None"));
    }

    void globalShortcutsUnavailableNoticeShowsWhenServiceIsMissing()
    {
        UiFixture fixture(configFile("unavailable"));
        fixture.globalShortcutsAvailable = false;
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("shortcuts")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QVERIFY(settings);

        QQuickItem *notice = nullptr;
        QQuickItem *globalPlayButton = nullptr;
        QTRY_VERIFY((notice = itemNamed(settings, QStringLiteral("globalShortcutsUnavailableNotice"))) != nullptr);
        QTRY_VERIFY((globalPlayButton = itemNamed(settings, QStringLiteral("globalShortcutButton_playPause"))) != nullptr);
        QVERIFY(notice->isVisible());
        QVERIFY(!globalPlayButton->isEnabled());
    }

    void customInAppShortcutsTriggerActionsInMainWindow()
    {
        UiFixture fixture(configFile("execute"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        // Rebind focusSearch from Ctrl+F to Ctrl+K.
        fixture.appShortcuts.setShortcut(QStringLiteral("focusSearch"), QStringLiteral("Ctrl+K"));
        QQuickItem *search = itemNamed(window, QStringLiteral("searchField"));
        QVERIFY(search);
        QVERIFY(!search->hasActiveFocus());

        // Old shortcut no longer focuses search; new shortcut focuses search.
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        QVERIFY(!search->hasActiveFocus());
        QTest::keyClick(window, Qt::Key_K, Qt::ControlModifier);
        QTRY_VERIFY(search->hasActiveFocus());

        // Rebind playPause and volumeUp, start playback, and trigger both shortcuts.
        fixture.appShortcuts.setShortcut(QStringLiteral("playPause"), QStringLiteral("Alt+P"));
        fixture.appShortcuts.setShortcut(QStringLiteral("volumeUp"), QStringLiteral("Alt+Up"));
        fixture.playback.controller()->setVolume(50);
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.playback.controller()->isPlaying(), 15'000);

        // Move focus out of the search field before triggering window shortcuts.
        window->contentItem()->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_P, Qt::AltModifier);
        QTRY_VERIFY(!fixture.playback.controller()->isPlaying());
        QTest::keyClick(window, Qt::Key_P, Qt::AltModifier);
        QTRY_VERIFY(fixture.playback.controller()->isPlaying());

        QTest::keyClick(window, Qt::Key_Up, Qt::AltModifier);
        QTRY_COMPARE(fixture.playback.controller()->volume(), 55);

        // Rebind back to Ctrl+Left, navigate, go back, then reset to Alt+Left and verify no ambiguity.
        fixture.appShortcuts.setShortcut(QStringLiteral("back"), QStringLiteral("Ctrl+Left"));
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("GenresPage"));
        QTest::keyClick(window, Qt::Key_Left, Qt::ControlModifier);
        QTRY_COMPARE(window->property("currentSection").toString(), QStringLiteral("HomePage"));

        fixture.appShortcuts.resetShortcut(QStringLiteral("back"));
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
        QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
        QTRY_COMPARE(window->property("currentSection").toString(), QStringLiteral("HomePage"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiShortcuts test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uishortcuts.moc"
