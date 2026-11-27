// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the bookmarks page and dialog. The tests use the real QML of the application with the fake server, on the offscreen platform.
#include "uifixture.h"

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

using namespace Flutterplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;

class TestUiBookmarks : public QObject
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
        if (!root) {
            return items;
        }
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    static QQuickItem *itemNamed(QQuickItem *root, const QString &name)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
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

    static QQuickItem *currentPage(QQuickWindow *window)
    {
        auto *stack = window->property("pageStack").value<QObject *>();
        return qobject_cast<QQuickItem *>(stack->property("currentItem").value<QObject *>());
    }

    static QString sectionOf(QQuickWindow *window)
    {
        return window->property("currentSection").toString();
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static QQuickItem *rowOf(QQuickItem *list, int row)
    {
        QQuickItem *item = nullptr;
        QMetaObject::invokeMethod(list, "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, row));
        return item;
    }

    static QString toolTipText(QObject *item)
    {
        QQmlExpression expr(qmlContext(item), item, QStringLiteral("QQC2.ToolTip.text"));
        return expr.evaluate().toString();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        QVERIFY(m_config.isValid());
    }

    void sidebarEntryAndEmptyState()
    {
        UiFixture fixture(configFile("empty"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());

        fixture.engine.globalObject().setProperty(QStringLiteral("testWindow"), fixture.engine.newQObject(fixture.window));
        fixture.engine.evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return a.text === 'Bookmarks'; })[0].trigger()"));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("BookmarksPage"));

        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(page, QStringLiteral("bookmarksList"))) != nullptr);
        QTRY_VERIFY(itemNamed(page, QStringLiteral("bookmarksPlaceholder")) != nullptr);
        QCOMPARE(prop<int>(fixture.bookmarksObject(), "count"), 0);

        auto *bookmarkCurrentAction = page->findChild<QObject *>(QStringLiteral("bookmarkCurrentAction"));
        QVERIFY(bookmarkCurrentAction);
        QVERIFY(!bookmarkCurrentAction->property("enabled").toBool());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        auto *menu = modeButton->findChild<QObject *>();
        Q_UNUSED(menu);
        // Find bookmarkPositionItem in the menu of PlaybackModeButton.
        const QJSValue item = fixture.engine.evaluate(QStringLiteral(
            "(function(btn) {"
            "  for (var i = 0; i < btn.data.length; ++i) {"
            "    var child = btn.data[i];"
            "    if (child && child.count !== undefined) {"
            "      for (var j = 0; j < child.count; ++j) {"
            "        var m = child.itemAt(j);"
            "        if (m && m.objectName === 'bookmarkPositionItem') return m;"
            "      }"
            "    }"
            "  }"
            "  return null;"
            "})"));
        QObject *menuItem = item.call({fixture.engine.newQObject(modeButton)}).toQObject();
        QVERIFY(menuItem);
        QVERIFY(!menuItem->property("enabled").toBool());
    }

    void createAndUpdateBookmarkThroughDialogs()
    {
        UiFixture fixture(configFile("create"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") > 300, 15'000);
        invoke(fixture.controllerObject(), "seek", qint64(8'000));
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") >= 7'500, 15'000);

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("BookmarksPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);

        auto *bookmarkCurrentAction = page->findChild<QObject *>(QStringLiteral("bookmarkCurrentAction"));
        QVERIFY(bookmarkCurrentAction);
        QTRY_VERIFY(bookmarkCurrentAction->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(bookmarkCurrentAction, "trigger"));

        auto *dialog = page->findChild<QObject *>(QStringLiteral("bookmarkDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("opened").toBool());
        auto *commentField = dialog->findChild<QQuickItem *>(QStringLiteral("bookmarkCommentField"));
        QVERIFY(commentField);
        commentField->setProperty("text", QStringLiteral("Intro solo"));
        auto *saveAction = dialog->findChild<QObject *>(QStringLiteral("bookmarkSaveAction"));
        QVERIFY(saveAction);
        QVERIFY(QMetaObject::invokeMethod(saveAction, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.bookmarksObject(), "count"), 1, 15'000);
        QQuickItem *list = itemNamed(page, QStringLiteral("bookmarksList"));
        QVERIFY(list);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QCOMPARE(itemNamed(row, QStringLiteral("bookmarkCommentLabel"))->property("text").toString(), QStringLiteral("Intro solo"));
        QVERIFY(!itemNamed(row, QStringLiteral("bookmarkPositionLabel"))->property("text").toString().isEmpty());

        // Update the bookmark through PlaybackModeButton's menu item.
        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        const QJSValue findMenuItem = fixture.engine.evaluate(QStringLiteral(
            "(function(btn) {"
            "  for (var i = 0; i < btn.data.length; ++i) {"
            "    var child = btn.data[i];"
            "    if (child && child.count !== undefined) {"
            "      for (var j = 0; j < child.count; ++j) {"
            "        var m = child.itemAt(j);"
            "        if (m && m.objectName === 'bookmarkPositionItem') return m;"
            "      }"
            "    }"
            "  }"
            "  return null;"
            "})"));
        QObject *menuItem = findMenuItem.call({fixture.engine.newQObject(modeButton)}).toQObject();
        QVERIFY(menuItem);
        QVERIFY(menuItem->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(menuItem, "triggered"));

        auto *barDialog = modeButton->findChild<QObject *>(QStringLiteral("bookmarkDialog"));
        QVERIFY(barDialog);
        QTRY_VERIFY(barDialog->property("opened").toBool());
        auto *barComment = barDialog->findChild<QQuickItem *>(QStringLiteral("bookmarkCommentField"));
        QVERIFY(barComment);
        barComment->setProperty("text", QStringLiteral("Updated solo"));
        barComment->forceActiveFocus();
        QTRY_VERIFY(barComment->hasActiveFocus());
        QTest::keyClick(fixture.window, Qt::Key_Return);
        QTRY_VERIFY(!barDialog->property("visible").toBool());

        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.bookmarks.first().comment, QStringLiteral("Updated solo"), 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(itemNamed(rowOf(list, 0), QStringLiteral("bookmarkCommentLabel"))->property("text").toString(),
                                  QStringLiteral("Updated solo"),
                                  15'000);
    }

    void resumeViaButtonClickEnterAndDelete()
    {
        UiFixture fixture(configFile("playdelete"));
        fixture.server.bookmarks.append({QStringLiteral("s0-0-2"),
                                         10'000,
                                         QStringLiteral("Bridge"),
                                         fixture.server.user,
                                         QStringLiteral("2026-11-19T08:00:00Z"),
                                         QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("BookmarksPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(page, QStringLiteral("bookmarksList"))) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.bookmarksObject(), "count"), 1, 15'000);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);

        // Resume with the play button.
        QQuickItem *playButton = itemNamed(row, QStringLiteral("bookmarkPlayButton"));
        QVERIFY(playButton);
        click(fixture.window, playButton);
        QTRY_COMPARE_WITH_TIMEOUT(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("s0-0-2"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") >= 9'500, 15'000);

        // Seek back, pause, and resume with Enter on the list row.
        invoke(fixture.controllerObject(), "seek", qint64(1'000));
        invoke(fixture.controllerObject(), "pause");
        QTRY_VERIFY_WITH_TIMEOUT(!prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        list->setProperty("currentIndex", 0);
        row->forceActiveFocus();
        QTRY_VERIFY(row->hasActiveFocus());
        QTest::keyClick(fixture.window, Qt::Key_Return);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") >= 9'500, 15'000);

        // Delete button removes the bookmark and shows the empty placeholder.
        QQuickItem *deleteButton = itemNamed(row, QStringLiteral("bookmarkDeleteButton"));
        QVERIFY(deleteButton);
        click(fixture.window, deleteButton);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.bookmarksObject(), "count"), 0, 15'000);
        QTRY_VERIFY(itemNamed(page, QStringLiteral("bookmarksPlaceholder")) != nullptr);
    }

    void offlineModeDisablesCreateAndDeleteWithTooltip()
    {
        UiFixture fixture(configFile("offline"));
        fixture.server.bookmarks.append({QStringLiteral("s0-0-0"),
                                         5'000,
                                         QStringLiteral("Start"),
                                         fixture.server.user,
                                         QStringLiteral("2026-11-19T08:00:00Z"),
                                         QStringLiteral("2026-11-19T08:00:00Z")});
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());

        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "hasSong"), 15'000);

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("BookmarksPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(page, QStringLiteral("bookmarksList"))) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.bookmarksObject(), "count"), 1, 15'000);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);

        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));

        auto *bookmarkCurrentAction = page->findChild<QObject *>(QStringLiteral("bookmarkCurrentAction"));
        QVERIFY(bookmarkCurrentAction);
        QTRY_VERIFY(!bookmarkCurrentAction->property("enabled").toBool());
        QCOMPARE(bookmarkCurrentAction->property("tooltip").toString(), QStringLiteral("Not available in offline mode"));

        QQuickItem *deleteButton = itemNamed(row, QStringLiteral("bookmarkDeleteButton"));
        QVERIFY(deleteButton);
        QTRY_VERIFY(!deleteButton->isEnabled());
        QCOMPARE(toolTipText(deleteButton), QStringLiteral("Not available in offline mode"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiBookmarks test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uibookmarks.moc"
