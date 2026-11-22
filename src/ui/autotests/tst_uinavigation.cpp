// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the window that act as a user does: key presses, clicks, and the navigation between pages.
// The tests use the real QML of the application with the fake server, on the offscreen platform.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QJSValue>
#include <QQmlComponent>
#include <QQmlProperty>
#include <QQuickItem>
#include <QQuickStyle>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::invoke;
using Testing::prop;
using Testing::setProp;

namespace
{
// The states of the search. The Rust and the C++ object have the same order, and QML reads them as numbers.
constexpr int kSearchIdle = 0;
constexpr int kSearchSearching = 1;
constexpr int kSearchDone = 2;

int searchStateOf(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    return Testing::prop<int>(fixture.searchObject(), "state");
#else
    return static_cast<int>(fixture.search.state());
#endif
}

QString searchQueryOf(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    return Testing::prop<QString>(fixture.searchObject(), "query");
#else
    return fixture.search.query();
#endif
}

auto offlineModeOf(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    return fixture.session.offlineModeOf();
#else
    return fixture.session.offlineMode();
#endif
}
} // namespace

class TestUiNavigation : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    static QString sectionOf(QQuickWindow *window)
    {
        return window->property("currentSection").toString();
    }

    /// The texts of the actions that the sidebar shows as selected.
    static QStringList selectedSidebarActions(QQmlApplicationEngine &engine, QQuickWindow *window)
    {
        engine.globalObject().setProperty(QStringLiteral("testWindow"), engine.newQObject(window));
        const QJSValue result = engine.evaluate(QStringLiteral(
            "(function() {"
            "  var actions = testWindow.globalDrawer.actions;"
            "  var selected = [];"
            "  for (var i = 0; i < actions.length; ++i) {"
            "    if (actions[i].checked) { selected.push(actions[i].text); }"
            "  }"
            "  return selected.join('|');"
            "})()"));
        Q_ASSERT(!result.isError());
        const QString text = result.toString();
        return text.isEmpty() ? QStringList() : text.split(QLatin1Char('|'));
    }

    static QQuickItem *searchField(QQuickWindow *window)
    {
        return window->findChild<QQuickItem *>(QStringLiteral("searchField"));
    }

    static QString focusedName(QQuickWindow *window)
    {
        QQuickItem *item = window->activeFocusItem();
        return item ? item->objectName() : QStringLiteral("(none)");
    }

    /// All items below an item, also the ones that the item does not own as QObject children.
    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    /// The item with an object name below an item. This also finds the items that a Repeater makes.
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

    /// The item with an object name in a menu or in one of its submenus. The items of a menu are not children of the menu in the
    /// tree of objects, so the function asks the menu.
    static QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
    {
        const QJSValue find = engine.evaluate(QStringLiteral(
            "(function(menu, name) {"
            "  function visit(m) {"
            "    for (var i = 0; i < m.count; ++i) {"
            "      var item = m.itemAt(i);"
            "      if (item.objectName === name) { return item; }"
            "      if (item.subMenu) { var found = visit(item.subMenu); if (found) { return found; } }"
            "    }"
            "    return null;"
            "  }"
            "  return visit(menu);"
            "})"));
        return find.call({engine.newQObject(menu), name}).toQObject();
    }

    /// The item with a button text that the user can click, for example a tab of the side panel.
    static QQuickItem *buttonWithText(QQuickWindow *window, const QString &text)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->metaObject()->indexOfProperty("text") >= 0 && item->property("text").toString() == text
                && item->metaObject()->indexOfSignal("clicked()") >= 0) {
                return item;
            }
        }
        return nullptr;
    }

    /// Press the keys for the characters of a text, one after the other.
    static void typeText(QQuickWindow *window, const QString &text)
    {
        for (const QChar character : text) {
            QTest::keyClick(window, character.toLatin1());
        }
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void scrollingTextMovesWhenWiderThanTheBox()
    {
        UiFixture fixture(configFile("marquee"));
        QVERIFY(fixture.load());
        QTest::failOnWarning(QRegularExpression(QStringLiteral(".")));

        QQmlComponent component(&fixture.engine, QStringLiteral("local.arae.araeplay.app"), QStringLiteral("ScrollingText"));
        QVERIFY2(component.isReady(), qPrintable(component.errorString()));
        QScopedPointer<QObject> object(component.createWithInitialProperties(
            {{QStringLiteral("text"), QStringLiteral("A very long line of text that cannot fit in a narrow box")},
             {QStringLiteral("pause"), 50}}));
        QVERIFY2(object, qPrintable(component.errorString()));
        auto *item = qobject_cast<QQuickItem *>(object.data());
        QVERIFY(item);
        item->setParentItem(fixture.window->contentItem());
        item->setWidth(40);
        QVERIFY(item->property("overflow").toReal() > 0);

        auto *label = item->childItems().constFirst();
        QCOMPARE(label->x(), 0.0);
        QTRY_VERIFY_WITH_TIMEOUT(label->x() < 0, 5000);

        // A text that fits stays still.
        item->setWidth(2000);
        QCOMPARE(item->property("overflow").toReal(), 0.0);
        QTRY_COMPARE(label->x(), 0.0);
    }

    void scrollingTextStaysInsideTheTextWhenTheWidthChanges()
    {
        UiFixture fixture(configFile("marqueeresize"));
        QVERIFY(fixture.load());
        QTest::failOnWarning(QRegularExpression(QStringLiteral(".")));

        QQmlComponent component(&fixture.engine, QStringLiteral("local.arae.araeplay.app"), QStringLiteral("ScrollingText"));
        QVERIFY2(component.isReady(), qPrintable(component.errorString()));
        QScopedPointer<QObject> object(component.createWithInitialProperties(
            {{QStringLiteral("text"), QStringLiteral("A very long line of text that cannot fit in a narrow box")},
             {QStringLiteral("pause"), 20}}));
        QVERIFY2(object, qPrintable(component.errorString()));
        auto *item = qobject_cast<QQuickItem *>(object.data());
        QVERIFY(item);
        item->setParentItem(fixture.window->contentItem());
        auto *label = item->childItems().constFirst();

        // The label never leaves the range from the start to the end of the text. This holds at every step of a resize,
        // also while the animation runs, so the box never shows a gap after the end or the start together with the end.
        auto verifyRange = [&]() {
            const qreal overflow = item->property("overflow").toReal();
            const qreal progress = item->property("progress").toReal();
            QVERIFY2(label->x() <= 0.0, qPrintable(QStringLiteral("x %1").arg(label->x())));
            QVERIFY2(label->x() >= -overflow - 0.001, qPrintable(QStringLiteral("x %1 overflow %2").arg(label->x()).arg(overflow)));
            QVERIFY2(qFuzzyCompare(label->x() + 1.0, -overflow * progress + 1.0), "x does not follow the progress");
            // The right edge of the text never ends before the right edge of the box, unless the text fits.
            if (overflow > 0) {
                QVERIFY2(label->x() + label->width() >= item->width() - 0.001, "gap after the end of the text");
            }
        };

        item->setWidth(60);
        const qreal textWidth = label->implicitWidth();
        QVERIFY(textWidth > 60);
        QTRY_VERIFY_WITH_TIMEOUT(label->x() < -5, 5000);
        for (int step = 0; step < 60; ++step) {
            item->setWidth(40 + (step * 37) % (static_cast<int>(textWidth) + 80));
            verifyRange();
            QTest::qWait(15);
            verifyRange();
        }

        // A box that is wider than the text shows the whole text from its start.
        item->setWidth(textWidth + 10);
        QCOMPARE(item->property("overflow").toReal(), 0.0);
        QTRY_COMPARE(label->x(), 0.0);
        QCOMPARE(item->property("progress").toReal(), 0.0);
    }

    /// The first view below an item that scrolls (a list or a grid) and has a content that is taller than the view.
    static QQuickItem *scrollView(QQuickItem *root)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->metaObject()->indexOfProperty("contentY") >= 0 && item->property("contentHeight").toReal() > item->height() + 1
                && item->width() > 100) {
                return item;
            }
        }
        return nullptr;
    }

    /// The page that the stack shows, or the root item of the window while the stack has no page.
    static QQuickItem *currentPage(QObject *pageStack)
    {
        auto *page = pageStack->property("currentItem").value<QQuickItem *>();
        return page ? page : qobject_cast<QQuickItem *>(pageStack);
    }

    void scrollPositionStaysAfterTheWayBack()
    {
        UiFixture fixture(configFile("scrollback"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(900, 360);
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QVERIFY(pageStack);

        struct Case {
            QString page;
            QVariantMap detail;
            QString detailPage;
        };
        const QList<Case> cases{
            {QStringLiteral("AlbumsPage"), {{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, QStringLiteral("SongsPage")},
            {QStringLiteral("ArtistsPage"), {{QStringLiteral("artistId"), QStringLiteral("ar0")}}, QStringLiteral("AlbumsPage")},
            {QStringLiteral("SongsPage"), {{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, QStringLiteral("SongsPage")},
        };
        for (const Case &testCase : cases) {
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, testCase.page)));
            QQuickItem *view = nullptr;
            QTRY_VERIFY_WITH_TIMEOUT((view = scrollView(currentPage(pageStack))) != nullptr, 10'000);
            QTest::qWait(300);
            const qreal target = (view->property("contentHeight").toReal() - view->height()) / 2;
            view->setProperty("contentY", target);
            const qreal before = view->property("contentY").toReal();
            QVERIFY2(before > 10, qPrintable(testCase.page));

                        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, testCase.detailPage), Q_ARG(QVariant, testCase.detail)));
            QCOMPARE(pageStack->property("depth").toInt(), 2);
            QTest::qWait(300);
            QVERIFY(QMetaObject::invokeMethod(pageStack, "pop", Q_ARG(QVariant, QVariant())));
            QTRY_COMPARE(pageStack->property("depth").toInt(), 1);
            QTest::qWait(500);
            QQuickItem *again = nullptr;
            QTRY_VERIFY((again = scrollView(currentPage(pageStack))) != nullptr);
            QVERIFY2(qAbs(again->property("contentY").toReal() - before) < 1.0,
                     qPrintable(QStringLiteral("%1: before %2 after %3").arg(testCase.page).arg(before).arg(again->property("contentY").toReal())));
        }
    }

    void scrollPositionStaysWhenThePageIsBuiltAgain()
    {
        // 12 artists with 5 albums of 5 songs: 300 songs. The model loads them in pages of 100.
        UiFixture fixture(configFile("scrollrebuild"), 12, 5, 5);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(900, 360);
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QVERIFY(pageStack);
        // The helper keeps the position from the origin of the content. A list moves its origin when it has laid out rows that it made from estimates,
        // so a new list can have another origin for the same rows. The test compares the position from the origin.
        const auto positionOf = [](QQuickItem *view) {
            return view->property("contentY").toReal() - view->property("originY").toReal();
        };

        for (const QString &page : {QStringLiteral("AlbumsPage"), QStringLiteral("SongsPage")}) {
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            QQuickItem *view = nullptr;
            QTRY_VERIFY_WITH_TIMEOUT((view = scrollView(currentPage(pageStack))) != nullptr, 10'000);
            QTest::qWait(300);
            // The view loads the next rows at the end of its content. The loop scrolls to the end until all rows are there.
            const int total = page == QLatin1String("AlbumsPage") ? 60 : 300;
            QVERIFY(page == QLatin1String("AlbumsPage") || view->property("count").toInt() < total); // Only the songs need more than one page.
            for (int step = 0; step < 40 && view->property("count").toInt() < total; ++step) {
                view->setProperty("contentY", view->property("contentHeight").toReal() - view->height());
                QTest::qWait(150);
            }
            QCOMPARE(view->property("count").toInt(), total);
            view->setProperty("contentY", view->property("contentHeight").toReal() - view->height());
            QTest::qWait(800); // The height of the content settles after the last rows have come.
            // The position is far below the first rows, but not at the end, where the view moves its content a little.
            view->setProperty("contentY", (view->property("contentHeight").toReal() - view->height()) * 0.8);
            QTest::qWait(300);
            const qreal before = positionOf(view);

            // The way through the sidebar builds the page again. The old page is gone.
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
            QTest::qWait(300);
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            QQuickItem *again = nullptr;
            QTRY_VERIFY_WITH_TIMEOUT((again = scrollView(currentPage(pageStack))) != nullptr, 10'000);
            // The new view may differ by a few pixels: the scroll bar of the old view changes the width of the cells while the page leaves.
            QTRY_VERIFY2_WITH_TIMEOUT(qAbs(positionOf(again) - before) < 60.0,
                                      qPrintable(QStringLiteral("%1: before %2 after %3 count %4").arg(page).arg(before).arg(positionOf(again)).arg(again->property("count").toInt())),
                                      10'000);
            QCOMPARE(window->property("currentSection").toString(), page);

            // A position that is set after the restore stays.
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            QTRY_VERIFY_WITH_TIMEOUT((again = scrollView(currentPage(pageStack))) != nullptr, 10'000);
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(positionOf(again) - before) < 60.0, 10'000);
            QVERIFY(QMetaObject::invokeMethod(again, "returnToBounds"));
            again->setProperty("contentY", 0);
            QTest::qWait(500);
            QCOMPARE(again->property("contentY").toReal(), 0.0);
        }
    }

    void sidebarShowsTheSection()
    {
        UiFixture fixture(configFile("section"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        auto call = [&](const char *function, const QString &page, const QVariantMap &properties = {}) {
            return QMetaObject::invokeMethod(window, function, Q_ARG(QString, page), Q_ARG(QVariant, properties));
        };
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QVERIFY(pageStack);

        // The start page.
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Home")});

        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Genres")});

        // A page from a link stays in the section. The way back does too.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QVERIFY(call("pushPage", QStringLiteral("SongsPage"), {{QStringLiteral("albumId"), QStringLiteral("al0-0")}}));
        QCOMPARE(pageStack->property("depth").toInt(), 2);
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Albums")});
        QVERIFY(QMetaObject::invokeMethod(pageStack, "pop", Q_ARG(QVariant, QVariant())));
        QTRY_COMPARE(pageStack->property("depth").toInt(), 1);
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Albums")});

        // The result of a search is not in the sidebar. An album from the results stays outside too.
        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("0001"))));
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QCOMPARE(sectionOf(window), QStringLiteral("SearchPage"));
        QVERIFY(selectedSidebarActions(fixture.engine, window).isEmpty());
        QVERIFY(call("pushPage", QStringLiteral("SongsPage"), {{QStringLiteral("albumId"), QStringLiteral("al1-0")}}));
        QVERIFY(selectedSidebarActions(fixture.engine, window).isEmpty());
        QVERIFY(QMetaObject::invokeMethod(pageStack, "pop", Q_ARG(QVariant, QVariant())));
        QTRY_COMPARE(pageStack->property("depth").toInt(), 1);
        QVERIFY(selectedSidebarActions(fixture.engine, window).isEmpty());

        // A click on an entry of the sidebar selects it.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Genres")});
    }

    void theSidebarHasNoSettingsEntries()
    {
        UiFixture fixture(configFile("sidebar"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        fixture.engine.globalObject().setProperty(QStringLiteral("testWindow"), fixture.engine.newQObject(fixture.window));
        const QJSValue result = fixture.engine.evaluate(QStringLiteral(
            "testWindow.globalDrawer.actions.filter(function(a) { return !a.separator; }).map(function(a) { return a.text; }).join('|')"));
        QCOMPARE(result.toString(), QStringLiteral("Home|Albums|Artists|Songs|Genres|Playlists|Favorites|History|Statistics|Listen together|Bookmarks|Radio"));
    }

    /// In offline mode the entry "Listen together" is off, with a tooltip. The other entries stay on. A manual offline
    /// mode ends with the click on "Go online", and the entry works again.
    void theListenTogetherEntryIsOffInOfflineMode()
    {
        UiFixture fixture(configFile("sidebaroffline"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        fixture.engine.globalObject().setProperty(QStringLiteral("testWindow"), fixture.engine.newQObject(fixture.window));
        const auto entry = [&fixture](const QString &text, const QString &property) {
            return fixture.engine
                .evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return a.text === '%1'; })[0].%2").arg(text, property))
                .toVariant();
        };
        QVERIFY(entry(QStringLiteral("Listen together"), QStringLiteral("enabled")).toBool());
        QVERIFY(entry(QStringLiteral("Albums"), QStringLiteral("enabled")).toBool());

        QVERIFY(offlineModeOf(fixture)->setManualOffline(true));
        QTRY_VERIFY(!entry(QStringLiteral("Listen together"), QStringLiteral("enabled")).toBool());
        QCOMPARE(entry(QStringLiteral("Listen together"), QStringLiteral("tooltip")).toString(), QStringLiteral("Not available in offline mode"));
        QVERIFY(entry(QStringLiteral("Albums"), QStringLiteral("enabled")).toBool());
        QVERIFY(entry(QStringLiteral("Genres"), QStringLiteral("enabled")).toBool());

        offlineModeOf(fixture)->goOnline();
        QTRY_VERIFY(entry(QStringLiteral("Listen together"), QStringLiteral("enabled")).toBool());
    }

    /// The window with the settings, or null.
    static QQuickWindow *settingsWindow(QQuickWindow *window)
    {
        return window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
    }

    /// Open a category of the settings window and return the window.
    static QQuickWindow *openSettings(QQuickWindow *window, const QString &category)
    {
        if (!QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, category))) {
            return nullptr;
        }
        return settingsWindow(window);
    }

    void searchWaitsForThreeCharactersAndAPause()
    {
        UiFixture fixture(configFile("trigger"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QQuickItem *field = searchField(window);
        QVERIFY(field);
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        QCOMPARE(focusedName(window), QStringLiteral("searchField"));
        // The pause is long, so that a slow machine cannot end it during a wait of the test. The test waits for the
        // search with the condition and not with the time.
        field->setProperty("delay", 3'000);

        // Two characters do not start a search, also not after a long pause.
        typeText(window, QStringLiteral("00"));
        QTest::qWait(800);
        QCOMPARE(searchStateOf(fixture), kSearchIdle);

        // Enter starts a search with two characters at once.
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(searchStateOf(fixture), kSearchSearching);
        QCOMPARE(searchQueryOf(fixture), QStringLiteral("00"));
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);

        // The third character starts a search only after the pause.
        typeText(window, QStringLiteral("0"));
        QTest::qWait(150);
        QCOMPARE(searchQueryOf(fixture), QStringLiteral("00"));
        QTRY_COMPARE_WITH_TIMEOUT(searchQueryOf(fixture), QStringLiteral("000"), 10'000);

        // A key inside the pause moves the start of the search back. One search runs for the text at the end.
        typeText(window, QStringLiteral("1"));
        QTest::qWait(300);
        QCOMPARE(searchQueryOf(fixture), QStringLiteral("000"));
        typeText(window, QStringLiteral("1"));
        QTest::qWait(300);
        QCOMPARE(searchQueryOf(fixture), QStringLiteral("000"));
        QTRY_COMPARE_WITH_TIMEOUT(searchQueryOf(fixture), QStringLiteral("00011"), 10'000);

        // An empty field clears the results at once. Enter in an empty field does nothing.
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QTest::keyClick(window, Qt::Key_A, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_Backspace);
        QCOMPARE(field->property("text").toString(), QString());
        QCOMPARE(searchStateOf(fixture), kSearchIdle);
        QVERIFY(searchQueryOf(fixture).isEmpty());
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(searchStateOf(fixture), kSearchIdle);

        // White space is not a text.
        typeText(window, QStringLiteral("   "));
        QTest::keyClick(window, Qt::Key_Return);
        QTest::qWait(600);
        QCOMPARE(searchStateOf(fixture), kSearchIdle);
    }

    void searchKeepsTheFocusInTheField()
    {
        UiFixture fixture(configFile("focus"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QQuickItem *field = searchField(window);
        QVERIFY(field);
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        QCOMPARE(focusedName(window), QStringLiteral("searchField"));

        // The first search opens the result page. Wait until the page is there and has settled.
        typeText(window, QStringLiteral("0001"));
        QTRY_COMPARE_WITH_TIMEOUT(sectionOf(window), QStringLiteral("SearchPage"), 5'000);
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QTest::qWait(1'000);
        QCOMPARE(focusedName(window), QStringLiteral("searchField"));

        // The user goes on to type. All keys reach the field, and the next search replaces the results.
        typeText(window, QStringLiteral("0"));
        QCOMPARE(field->property("text").toString(), QStringLiteral("00010"));
        QTRY_COMPARE_WITH_TIMEOUT(searchQueryOf(fixture), QStringLiteral("00010"), 2'000);
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QCOMPARE(focusedName(window), QStringLiteral("searchField"));

        // A search from another page, with the page stack deeper than one page, also keeps the focus.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTest::qWait(500);
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE_WITH_TIMEOUT(sectionOf(window), QStringLiteral("SearchPage"), 5'000);
        QTest::qWait(1'000);
        QCOMPARE(focusedName(window), QStringLiteral("searchField"));
    }

    static int stackDepth(QQuickWindow *window)
    {
        return window->property("pageStack").value<QObject *>()->property("depth").toInt();
    }

    static bool openPage(QQuickWindow *window, const QString &page)
    {
        return QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page));
    }

    static bool pushAlbum(QQuickWindow *window, const QString &albumId)
    {
        const QVariant properties = QVariantMap{{QStringLiteral("albumId"), albumId}};
        return QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties));
    }

    void backGoesToThePageBefore()
    {
        UiFixture fixture(configFile("historyback"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QQuickItem *back = itemNamed(window->contentItem(), QStringLiteral("backButton"));
        QVERIFY(back);

        // The start page has no page before it.
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QVERIFY(!back->isEnabled());

        // A change of the section gives the button a page to show. The sidebar follows the way back.
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QVERIFY(back->isEnabled());
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Genres")});
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Home")});
        QVERIFY(!back->isEnabled());

        // A page above the first page goes first. Then the section before comes back with its whole stack.
        QVERIFY(openPage(window, QStringLiteral("ArtistsPage")));
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QCOMPARE(stackDepth(window), 2);
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QCOMPARE(stackDepth(window), 1);
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("ArtistsPage"));
        QCOMPARE(stackDepth(window), 2);
        click(window, back);
        QTRY_COMPARE(stackDepth(window), 1);
        QCOMPARE(sectionOf(window), QStringLiteral("ArtistsPage"));
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Artists")});
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QVERIFY(!back->isEnabled());
    }

    void aRepeatedVisitMakesNoEntry()
    {
        UiFixture fixture(configFile("historyrepeat"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QQuickItem *back = itemNamed(window->contentItem(), QStringLiteral("backButton"));
        QVERIFY(back);

        // The same page again, also through the playlists entries, gives one entry.
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QVERIFY(!back->isEnabled());

        // The same page on top of the stack is not pushed again.
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QCOMPARE(stackDepth(window), 2);
        QVERIFY(pushAlbum(window, QStringLiteral("al0-1")));
        QCOMPARE(stackDepth(window), 3);

        // Home twice at the main view gives no entry, too.
        QQuickItem *home = itemNamed(window->contentItem(), QStringLiteral("homeButton"));
        QVERIFY(home);
        click(window, home);
        QCOMPARE(stackDepth(window), 1);
        click(window, home);
        click(window, back);
        QCOMPARE(stackDepth(window), 3);
        click(window, back);
        click(window, back);
        QTRY_COMPARE(stackDepth(window), 1);
        QVERIFY(!back->isEnabled());
    }

    void homeShowsTheMainViewFromAnyPage()
    {
        UiFixture fixture(configFile("historyhome"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QQuickItem *home = itemNamed(window->contentItem(), QStringLiteral("homeButton"));
        QQuickItem *back = itemNamed(window->contentItem(), QStringLiteral("backButton"));
        QVERIFY(home && back);
        QVERIFY(home->isEnabled());

        // From an album page in another section.
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QCOMPARE(stackDepth(window), 2);
        click(window, home);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(stackDepth(window), 1);
        QCOMPARE(selectedSidebarActions(fixture.engine, window), QStringList{QStringLiteral("Home")});

        // The way back from the main view shows the page that the user left.
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("GenresPage"));
        QCOMPARE(stackDepth(window), 2);

        // From the shared playlists.
        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, true)));
        click(window, home);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QVERIFY(window->property("sharedPlaylistsSection").toBool() == false);
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("PlaylistsPage"));
        QVERIFY(window->property("sharedPlaylistsSection").toBool());
    }

    void homeFromTheSearchClearsTheSearch()
    {
        UiFixture fixture(configFile("historysearch"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QQuickItem *field = searchField(window);
        QQuickItem *home = itemNamed(window->contentItem(), QStringLiteral("homeButton"));
        QQuickItem *back = itemNamed(window->contentItem(), QStringLiteral("backButton"));
        QVERIFY(field && home && back);

        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        typeText(window, QStringLiteral("0001"));
        QTRY_COMPARE_WITH_TIMEOUT(sectionOf(window), QStringLiteral("SearchPage"), 5'000);
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QCOMPARE(field->property("text").toString(), QStringLiteral("0001"));
        QVERIFY(pushAlbum(window, QStringLiteral("al1-0")));

        click(window, home);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(stackDepth(window), 1);
        QCOMPARE(field->property("text").toString(), QString());
        QVERIFY(searchQueryOf(fixture).isEmpty());
        QCOMPARE(searchStateOf(fixture), kSearchIdle);
        // The result page is gone from the history, and the main view has no page before it.
        QVERIFY(!back->isEnabled());

        // A new search after Home works again.
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        typeText(window, QStringLiteral("0002"));
        QTRY_COMPARE_WITH_TIMEOUT(sectionOf(window), QStringLiteral("SearchPage"), 5'000);
        QTRY_COMPARE_WITH_TIMEOUT(searchQueryOf(fixture), QStringLiteral("0002"), 5'000);
        QVERIFY(back->isEnabled());
        // An empty field removes the result page from the history.
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QCOMPARE(field->property("text").toString(), QStringLiteral("0002"));
        QTest::keyClick(window, Qt::Key_F, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_A, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_Backspace);
        QVERIFY(searchQueryOf(fixture).isEmpty());
        click(window, back);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QVERIFY(!back->isEnabled());
    }

    void theKeysAndTheMouseButtonGoBackAndHome()
    {
        UiFixture fixture(configFile("historykeys"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("GenresPage")));
        QVERIFY(openPage(window, QStringLiteral("ArtistsPage")));
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QTest::qWait(500);

        // Alt+Home.
        QTest::keyClick(window, Qt::Key_Home, Qt::AltModifier);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(stackDepth(window), 1);
        QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
        QCOMPARE(sectionOf(window), QStringLiteral("ArtistsPage"));
        QCOMPARE(stackDepth(window), 2);

        // Alt+Left.
        QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
        QTRY_COMPARE(stackDepth(window), 1);
        QCOMPARE(sectionOf(window), QStringLiteral("ArtistsPage"));
        QTest::keyClick(window, Qt::Key_Left, Qt::AltModifier);
        QCOMPARE(sectionOf(window), QStringLiteral("GenresPage"));

        // The back button of the mouse, over the page.
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QTest::qWait(300);
        QTest::mouseClick(window, Qt::BackButton, Qt::NoModifier, QPoint(window->width() / 2, window->height() / 2));
        QCOMPARE(sectionOf(window), QStringLiteral("GenresPage"));

        // Alt+Home.
        QVERIFY(pushAlbum(window, QStringLiteral("al0-0")));
        QTest::keyClick(window, Qt::Key_Home, Qt::AltModifier);
        QCOMPARE(sectionOf(window), QStringLiteral("HomePage"));
        QCOMPARE(stackDepth(window), 1);
    }

    void scrollPositionStaysAfterBackAndHome()
    {
        UiFixture fixture(configFile("historyscroll"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(900, 360);
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QQuickItem *back = itemNamed(window->contentItem(), QStringLiteral("backButton"));
        QVERIFY(back);
        // The Home page has no scroll memory: it shows its top again. The albums page has one.
        QVERIFY(openPage(window, QStringLiteral("AlbumsPage")));

        QQuickItem *view = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((view = scrollView(currentPage(pageStack))) != nullptr, 10'000);
        QTest::qWait(300);
        view->setProperty("contentY", (view->property("contentHeight").toReal() - view->height()) / 2);
        const qreal before = view->property("contentY").toReal();
        QVERIFY(before > 10);

        // The way back and a new visit of the section show the position again.
        for (const bool useBack : {true, false}) {
            QVERIFY(openPage(window, QStringLiteral("GenresPage")));
            QTest::qWait(300);
            if (useBack) {
                click(window, back);
            } else {
                QVERIFY(openPage(window, QStringLiteral("AlbumsPage")));
            }
            QCOMPARE(sectionOf(window), QStringLiteral("AlbumsPage"));
            QQuickItem *again = nullptr;
            QTRY_VERIFY_WITH_TIMEOUT((again = scrollView(currentPage(pageStack))) != nullptr, 10'000);
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(again->property("contentY").toReal() - before) < 60.0, 10'000);
            view = again;
        }
    }

    void songRowsPlayOnDoubleClickAndEnterOnly()
    {
        UiFixture fixture(configFile("rows"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        // A result of a search: one click selects, a double click plays.
        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("Song 0001-0-02"))));
        QTRY_COMPARE_WITH_TIMEOUT(searchStateOf(fixture), kSearchDone, 15'000);
        QVERIFY(!prop<QVariantList>(fixture.searchObject(), "songs").isEmpty());
        QTest::qWait(700);
        const QString title = prop<QVariantList>(fixture.searchObject(), "songs").constFirst().value<Song>().title;
        QQuickItem *row = nullptr;
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->metaObject()->indexOfSignal("activated()") >= 0 && item->property("modelData").isValid()
                && item->property("modelData").value<Song>().title == title) {
                row = item;
            }
        }
        QVERIFY2(row, "no row for the song in the result page");
        QVERIFY(prop<int>(fixture.queueObject(), "count") == 0);
        click(window, row);
        QTest::qWait(500);
        QCOMPARE(prop<int>(fixture.queueObject(), "count"), 0);

        QTest::mouseDClick(window, Qt::LeftButton, Qt::NoModifier, row->mapToScene(QPointF(row->width() / 2, row->height() / 2)).toPoint());
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 1, 5'000);
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").title, title);

        // Enter on a focused row plays too.
        invoke(fixture.queueObject(), "clear");
        row->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 1, 5'000);
    }

    void barTextBoxHasOneFixedWidth()
    {
        UiFixture fixture(configFile("barwidth"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "hasSong"), 15'000);
        QTest::qWait(700);

        QQuickItem *box = nullptr;
        QQuickItem *buttons = nullptr;
        QQuickItem *title = nullptr;
        QTRY_VERIFY((box = itemNamed(window->contentItem(), QStringLiteral("barTextBox"))) != nullptr);
        QVERIFY((buttons = itemNamed(window->contentItem(), QStringLiteral("barButtons"))) != nullptr);
        QVERIFY((title = itemNamed(window->contentItem(), QStringLiteral("barTitle"))) != nullptr);
        const auto buttonsX = [&]() { return buttons->mapToScene(QPointF(0, 0)).x(); };
        const auto boxRight = [&]() { return box->mapToScene(QPointF(box->width(), 0)).x(); };


        QQmlComponent units(&fixture.engine);
        units.setData("import QtQml\nimport org.kde.kirigami as Kirigami\nQtObject { property real gridUnit: Kirigami.Units.gridUnit }", QUrl());
        std::unique_ptr<QObject> unitObject(units.create());
        QVERIFY2(unitObject, qPrintable(units.errorString()));
        const qreal gridUnit = unitObject->property("gridUnit").toReal();
        // A short title and a very long title: the box and the buttons stay at the same place.
        const QString original = title->property("text").toString();
        QVERIFY(title->setProperty("text", QStringLiteral("Short")));
        QTest::qWait(300);
        const qreal shortWidth = box->width();
        const qreal shortButtonsX = buttonsX();
        QVERIFY(title->setProperty("text", QString(original + QStringLiteral(" and a very long ending that does not fit in the box of the text"))));
        QTest::qWait(300);
        // A window that is too narrow makes the box smaller, and all the buttons stay inside the window.
        const int wideWidth = window->width();
        window->resize(window->minimumWidth(), window->height());
        QTRY_VERIFY(box->width() < shortWidth);
        QVERIFY(box->width() >= 3 * gridUnit);
        window->resize(wideWidth, window->height());
        QTRY_COMPARE(box->width(), shortWidth);
        QCOMPARE(buttonsX(), shortButtonsX);
        // The box is 8.5 grid units wide, and the buttons follow after a gap of 1 grid unit.
        QCOMPARE(shortWidth, 8.5 * gridUnit);
        QCOMPARE(buttonsX() - boxRight(), gridUnit);
        QVERIFY(title->property("overflow").toReal() > 0);
    }

    void barButtonsChangeTheModesAndThePanel()
    {
        UiFixture fixture(configFile("bar"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QObject *queue = fixture.queueObject();
        QTest::qWait(700);

        // One repeat button goes through the modes: off, all, once, off. The text names the mode.
        QQuickItem *repeat = nullptr;
        QTRY_VERIFY((repeat = buttonWithText(window, QStringLiteral("Repeat: off"))) != nullptr);
        click(window, repeat);
        QTRY_COMPARE(prop<int>(queue, "repeat"), 1); // The core sends the mode back to the queue.
        QTRY_VERIFY((repeat = buttonWithText(window, QStringLiteral("Repeat: all"))) != nullptr);
        click(window, repeat);
        QTRY_COMPARE(prop<int>(queue, "repeat"), 2); // The core sends the mode back to the queue.
        QTRY_VERIFY((repeat = buttonWithText(window, QStringLiteral("Repeat: once"))) != nullptr);
        click(window, repeat);
        QTRY_COMPARE(prop<int>(queue, "repeat"), 0); // The core sends the mode back to the queue.
        QTRY_VERIFY(buttonWithText(window, QStringLiteral("Repeat: off")) != nullptr);

        QQuickItem *shuffle = nullptr;
        QTRY_VERIFY((shuffle = buttonWithText(window, QStringLiteral("Shuffle: off"))) != nullptr);
        click(window, shuffle);
        QTRY_VERIFY(prop<bool>(queue, "shuffle")); // The core sends the switch back to the queue.
        QTRY_VERIFY((shuffle = buttonWithText(window, QStringLiteral("Shuffle: on"))) != nullptr);
        click(window, shuffle);
        QTRY_VERIFY(!prop<bool>(queue, "shuffle"));

        // The mute button keeps the volume and brings it back.
        setProp(fixture.controllerObject(), "volume", 40);
        QTRY_COMPARE(prop<int>(fixture.controllerObject(), "volume"), 40);
        QQuickItem *mute = nullptr;
        QTRY_VERIFY((mute = buttonWithText(window, QStringLiteral("Mute"))) != nullptr);
        click(window, mute);
        QTRY_COMPARE(prop<int>(fixture.controllerObject(), "volume"), 0);
        QTRY_VERIFY((mute = buttonWithText(window, QStringLiteral("Unmute"))) != nullptr);
        click(window, mute);
        QTRY_COMPARE(prop<int>(fixture.controllerObject(), "volume"), 40);

        // The queue button opens the side panel on the queue, and closes it again.
        QQuickItem *queueButton = nullptr;
        QTRY_VERIFY((queueButton = buttonWithText(window, QStringLiteral("Queue"))) != nullptr);
        click(window, queueButton);
        QVERIFY(prop<bool>(fixture.settingsObject(), "sidePanelVisible"));
        QCOMPARE(prop<QString>(fixture.settingsObject(), "sidePanelModule"), QStringLiteral("queue"));
        click(window, queueButton);
        QVERIFY(!prop<bool>(fixture.settingsObject(), "sidePanelVisible"));
    }

    void artistAndAlbumOfTheSongOpenTheirPages()
    {
        UiFixture fixture(configFile("links"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 5, 10'000);
        QTest::qWait(700);

        // The bar has the links: the text of a ScrollingText is its first child (a NameLink).
        const auto barLink = [window](const QString &name) -> QQuickItem * {
            QQuickItem *line = itemNamed(window->contentItem(), name);
            return line && line->property("linked").toBool() ? line->childItems().constFirst() : nullptr;
        };
        QQuickItem *album = nullptr;
        QTRY_VERIFY((album = barLink(QStringLiteral("barAlbum"))) != nullptr);
        const int depth = window->property("pageStack").value<QObject *>()->property("depth").toInt();
        click(window, album);
        QTRY_COMPARE(window->property("pageStack").value<QObject *>()->property("depth").toInt(), depth + 1);
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = barLink(QStringLiteral("barArtist"))) != nullptr);
        click(window, artist);
        QTRY_COMPARE(window->property("pageStack").value<QObject *>()->property("depth").toInt(), depth + 2);
    }

    void theVolumeSliderHasNoTickMarksAndKeepsItsStep()
    {
        UiFixture fixture(configFile("volumeslider"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        setProp(fixture.controllerObject(), "volume", 40);
        QQuickItem *slider = nullptr;
        QTRY_VERIFY((slider = itemNamed(window->contentItem(), QStringLiteral("volumeSlider"))) != nullptr);
        QCOMPARE(slider->property("stepSize").toDouble(), 1.0);
        // The style draws the tick marks when its active control is "ticks".
        const auto background = slider->property("background").value<QQuickItem *>();
        QVERIFY(background);
        QVERIFY(background->property("activeControl").toString() != QLatin1String("ticks"));
        // One key press still changes the volume by one step.
        // The volume of the core arrives after the call. The key press starts from it.
        QTRY_COMPARE(slider->property("value").toDouble(), 40.0);
        slider->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Right);
        QTRY_COMPARE(slider->property("value").toDouble(), 41.0);
    }

    void equalizerModuleControlsTheEqualizer()
    {
        UiFixture fixture(configFile("equalizer"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QObject *equalizer = fixture.equalizerObject();
        QObject *panel = window->property("contextDrawer").value<QObject *>();
        QTest::keyClick(window, Qt::Key_F9);
        QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
        QQuickItem *tab = nullptr;
        QTRY_VERIFY((tab = itemNamed(window->contentItem(), QStringLiteral("panelTab_equalizer"))) != nullptr);
        click(window, tab);
        QCOMPARE(prop<QString>(fixture.settingsObject(), "sidePanelModule"), QStringLiteral("equalizer"));

        // The switch turns the equalizer on.
        QQuickItem *toggle = nullptr;
        QTRY_VERIFY((toggle = window->findChild<QQuickItem *>(QStringLiteral("equalizerSwitch"))) != nullptr);
        QVERIFY(!prop<bool>(equalizer, "enabled"));
        click(window, toggle);
        QVERIFY(prop<bool>(equalizer, "enabled"));

        // The keys change the gain of a band. Each step is half a decibel.
        QQuickItem *band = nullptr;
        QTRY_VERIFY((band = itemNamed(window->contentItem(), QStringLiteral("bandSlider3"))) != nullptr);
        QQuickItem *slider = itemNamed(band, QStringLiteral("gainSlider"));
        QVERIFY(slider);
        slider->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Up);
        QTest::keyClick(window, Qt::Key_Up);
        QCOMPARE(prop<QVariantList>(equalizer, "gainsDb")[3].toDouble(), 1.0);
        QVERIFY(prop<QString>(equalizer, "currentPreset").isEmpty());
        // A double click on the slider puts it back to 0 dB.
        const QPointF centre = slider->mapToScene(QPointF(slider->width() / 2, slider->height() / 2));
        QTest::mouseDClick(window, Qt::LeftButton, Qt::NoModifier, centre.toPoint());
        QCOMPARE(prop<QVariantList>(equalizer, "gainsDb")[3].toDouble(), 0.0);

        // The box of the presets sets the gains of a preset.
        QQuickItem *presets = window->findChild<QQuickItem *>(QStringLiteral("equalizerPresetBox"));
        QVERIFY(presets);
        QVERIFY(QMetaObject::invokeMethod(presets, "activated", Q_ARG(int, 1)));
        QCOMPARE(prop<QString>(equalizer, "currentPreset"), QStringLiteral("bass-boost"));
    }

    void theAudioCategoryControlsReplayGain()
    {
        UiFixture fixture(configFile("audio"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QObject *replayGain = fixture.replayGainObject();

        // The link in the equalizer module opens the audio category of the settings window.
        QObject *panel = window->property("contextDrawer").value<QObject *>();
        QTest::keyClick(window, Qt::Key_F9);
        QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
        QQuickItem *tab = nullptr;
        QTRY_VERIFY((tab = itemNamed(window->contentItem(), QStringLiteral("panelTab_equalizer"))) != nullptr);
        click(window, tab);
        QQuickItem *link = nullptr;
        QTRY_VERIFY((link = itemNamed(window->contentItem(), QStringLiteral("audioSettingsLink"))) != nullptr);
        click(window, link);
        QQuickWindow *settings = settingsWindow(window);
        QVERIFY(settings);
        QTRY_VERIFY(settings->isVisible());
        QTRY_COMPARE(settings->property("currentCategory").toString(), QStringLiteral("audio"));

        // The default mode is "album in order, else track". The mode "off" disables the other controls.
        QQuickItem *modeBox = nullptr;
        QTRY_VERIFY((modeBox = itemNamed(settings->contentItem(), QStringLiteral("replayGainModeBox"))) != nullptr);
        QQuickItem *preamp = itemNamed(settings->contentItem(), QStringLiteral("replayGainPreampSlider"));
        QQuickItem *clipping = itemNamed(settings->contentItem(), QStringLiteral("replayGainClippingBox"));
        QVERIFY(preamp && clipping);
        QCOMPARE(prop<int>(replayGain, "mode"), 3);
        QVERIFY(preamp->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(modeBox, "activated", Q_ARG(int, 0)));
        QCOMPARE(prop<int>(replayGain, "mode"), 0);
        QVERIFY(!preamp->isEnabled());
        QVERIFY(!clipping->isEnabled());

        // The last mode of the list is "album in order, else track".
        QVERIFY(QMetaObject::invokeMethod(modeBox, "activated", Q_ARG(int, 3)));
        QCOMPARE(prop<int>(replayGain, "mode"), 3);
        QVERIFY(preamp->isEnabled());
        QVERIFY(clipping->isEnabled());

        // The keys move the preamp by half a decibel.
        settings->requestActivate();
        preamp->forceActiveFocus();
        QTest::keyClick(settings, Qt::Key_Right);
        QTest::keyClick(settings, Qt::Key_Right);
        QTest::keyClick(settings, Qt::Key_Right);
        QCOMPARE(prop<double>(replayGain, "preampDb"), 1.5);

        QVERIFY(prop<bool>(replayGain, "preventClipping"));
        click(settings, clipping);
        QVERIFY(!prop<bool>(replayGain, "preventClipping"));

        // The controller has the options.
        QCOMPARE(prop<int>(fixture.replayGainObject(), "mode"), 3);
        QCOMPARE(prop<double>(fixture.replayGainObject(), "preampDb"), 1.5);
        QVERIFY(!prop<bool>(fixture.replayGainObject(), "preventClipping"));
    }

    void theAudioCategoryChangesTheMaximumStreamBitRate()
    {
        UiFixture fixture(configFile("bitrate"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QObject *panel = window->property("contextDrawer").value<QObject *>();
        QTest::keyClick(window, Qt::Key_F9);
        QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
        QQuickItem *tab = nullptr;
        QTRY_VERIFY((tab = itemNamed(window->contentItem(), QStringLiteral("panelTab_equalizer"))) != nullptr);
        click(window, tab);
        QQuickItem *link = nullptr;
        QTRY_VERIFY((link = itemNamed(window->contentItem(), QStringLiteral("audioSettingsLink"))) != nullptr);
        click(window, link);
        QQuickWindow *settings = settingsWindow(window);
        QVERIFY(settings);
        QTRY_VERIFY(settings->isVisible());
        QTRY_COMPARE(settings->property("currentCategory").toString(), QStringLiteral("audio"));

        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings->contentItem(), QStringLiteral("maxStreamBitRateBox"))) != nullptr);
        QCOMPARE(prop<int>(fixture.playbackObject(), "maxStreamBitRate"), 0);
        QCOMPARE(box->property("currentIndex").toInt(), 0);
        QCOMPARE(box->property("currentText").toString(), QStringLiteral("Original (no limit)"));

        // The list is 0, 64, 96, 128, 192, 256, 320. Index 4 is 192.
        QVERIFY(QMetaObject::invokeMethod(box, "activated", Q_ARG(int, 4)));
        QCOMPARE(prop<int>(fixture.playbackObject(), "maxStreamBitRate"), 192);
        QTRY_COMPARE(box->property("currentText").toString(), QStringLiteral("192 kbps"));
    }

    void theHeartAndTheStarsOfTheNowPlayingModuleMarkTheSong()
    {
        UiFixture fixture(configFile("marks"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 2);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        const QString id = prop<Song>(fixture.controllerObject(), "currentSong").id;
        QCOMPARE(id, QStringLiteral("s1-0-2"));
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("nowplaying"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);

        // The heart of the bar and the heart of the module are two views of one mark.
        QQuickItem *barHeart = nullptr;
        QQuickItem *moduleHeart = nullptr;
        QTRY_VERIFY((barHeart = itemNamed(window->contentItem(), QStringLiteral("barFavoriteButton"))) != nullptr);
        QTRY_VERIFY((moduleHeart = itemNamed(window->contentItem(), QStringLiteral("moduleFavoriteButton"))) != nullptr);
        QVERIFY(!barHeart->property("starred").toBool());
        click(window, barHeart);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.server.starredIds.contains(id), 5'000);
        QVERIFY(barHeart->property("starred").toBool());
        QVERIFY(moduleHeart->property("starred").toBool());
        click(window, moduleHeart);
        QTRY_VERIFY_WITH_TIMEOUT(!fixture.server.starredIds.contains(id), 5'000);
        QVERIFY(!barHeart->property("starred").toBool());

        // A click on a star sets the rating, and a click on the star of the rating takes it away.
        QQuickItem *third = nullptr;
        QTRY_VERIFY((third = itemNamed(window->contentItem(), QStringLiteral("ratingStar3"))) != nullptr);
        click(window, third);
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.ratings.value(id), 3, 5'000);
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").rating, 3);
        QCOMPARE(QQmlProperty(third, QStringLiteral("icon.name")).read().toString(), QStringLiteral("starred-symbolic"));
        QQuickItem *fourth = itemNamed(window->contentItem(), QStringLiteral("ratingStar4"));
        QVERIFY(fourth);
        QCOMPARE(QQmlProperty(fourth, QStringLiteral("icon.name")).read().toString(), QStringLiteral("non-starred-symbolic"));
        click(window, third);
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.ratings.value(id), 0, 5'000);
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").rating, 0);
        QVERIFY(prop<QString>(fixture.annotationsObject(), "errorMessage").isEmpty());
    }

    void theMenuOfASongHasTheFavoriteAndTheRatingItems()
    {
        UiFixture fixture(configFile("songmenu"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QTest::qWait(700);

        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(window->contentItem(), QStringLiteral("songList"))) != nullptr);
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(menu);
        Song song;
        song.id = QStringLiteral("s2-0-1");
        song.title = QStringLiteral("A song");
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));
        QObject *favorite = menuItemNamed(fixture.engine, menu, QStringLiteral("favoriteMenuItem"));
        QObject *fourStars = menuItemNamed(fixture.engine, menu, QStringLiteral("ratingMenuItem4"));
        QVERIFY(favorite);
        QVERIFY(fourStars);
        QCOMPARE(favorite->property("text").toString(), QStringLiteral("Add to favorites"));
        QVERIFY(QMetaObject::invokeMethod(favorite, "triggered"));
        QTRY_VERIFY_WITH_TIMEOUT(fixture.server.starredIds.contains(song.id), 5'000);
        QVERIFY(QMetaObject::invokeMethod(fourStars, "triggered"));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.ratings.value(song.id), 4, 5'000);

        // The menu of a song that has a mark shows the state.
        song.starredAt = QStringLiteral("2026-11-05T10:00:00Z");
        song.rating = 4;
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));
        QCOMPARE(favorite->property("text").toString(), QStringLiteral("Remove from favorites"));
        QVERIFY(fourStars->property("checked").toBool());
        QVERIFY(!menuItemNamed(fixture.engine, menu, QStringLiteral("ratingMenuItem5"))->property("checked").toBool());
    }

    void thePlaybackCategoryAndTheBarMenuControlScrobbling()
    {
        UiFixture fixture(configFile("scrobbling"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QObject *scrobbler = fixture.scrobblerObject();
        QVERIFY(prop<bool>(scrobbler, "enabled"));
        QVERIFY(!prop<bool>(scrobbler, "privateMode"));

        QQuickWindow *settings = openSettings(window, QStringLiteral("playback"));
        QVERIFY(settings);
        QQuickItem *scrobbleBox = nullptr;
        QQuickItem *privateBox = nullptr;
        QTRY_VERIFY((scrobbleBox = itemNamed(settings->contentItem(), QStringLiteral("scrobbleBox"))) != nullptr);
        QTRY_VERIFY((privateBox = itemNamed(settings->contentItem(), QStringLiteral("privateModeBox"))) != nullptr);
        QVERIFY(scrobbleBox->property("checked").toBool());
        QVERIFY(!privateBox->property("checked").toBool());
        click(settings, privateBox);
        QVERIFY(prop<bool>(scrobbler, "privateMode"));
        click(settings, scrobbleBox);
        QVERIFY(!prop<bool>(scrobbler, "enabled"));
        click(settings, scrobbleBox);
        click(settings, privateBox);
        QVERIFY(prop<bool>(scrobbler, "enabled"));
        QVERIFY(!prop<bool>(scrobbler, "privateMode"));

        // The menu of the play modes in the bar has a switch for the private mode.
        auto *modeButton = window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        QObject *item = modeButton->findChild<QObject *>(QStringLiteral("privateModeItem"));
        QVERIFY(item);
        QVERIFY(!item->property("checked").toBool());
        QVERIFY(QMetaObject::invokeMethod(item, "activated"));
        QVERIFY(prop<bool>(scrobbler, "privateMode"));
        QVERIFY(item->property("checked").toBool());
        QVERIFY(QMetaObject::invokeMethod(item, "activated"));
        QVERIFY(!prop<bool>(scrobbler, "privateMode"));
    }

    void sidePanelOpensAndRemembersItsState()
    {
        const QString file = configFile("panel");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(fixture.connectToServer());
            QVERIFY(fixture.activate());
            QQuickWindow *window = fixture.window;
            QObject *panel = window->property("contextDrawer").value<QObject *>();
            QVERIFY(panel);
            QVERIFY(!panel->property("drawerOpen").toBool());
            QVERIFY(!prop<bool>(fixture.settingsObject(), "sidePanelVisible"));

            // The shortcut opens the panel. The first module is the queue.
            QTest::keyClick(window, Qt::Key_F9);
            QVERIFY(prop<bool>(fixture.settingsObject(), "sidePanelVisible"));
            QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
            QCOMPARE(panel->property("activeModule").value<QObject *>()->property("moduleId").toString(), QStringLiteral("queue"));

            // The button of the other module selects it.
            QQuickItem *tab = nullptr;
            QTRY_VERIFY((tab = itemNamed(window->contentItem(), QStringLiteral("panelTab_nowplaying"))) != nullptr);
            click(window, tab);
            QCOMPARE(prop<QString>(fixture.settingsObject(), "sidePanelModule"), QStringLiteral("nowplaying"));
            QCOMPARE(panel->property("activeModule").value<QObject *>()->property("moduleId").toString(), QStringLiteral("nowplaying"));

            // The toggle button of the window closes the panel, and the shortcut opens it again.
            QQuickItem *toggle = nullptr;
            QTRY_VERIFY((toggle = buttonWithText(window, QStringLiteral("Side panel"))) != nullptr);
            click(window, toggle);
            QVERIFY(!prop<bool>(fixture.settingsObject(), "sidePanelVisible"));
            QTRY_COMPARE(panel->property("position").toDouble(), 0.0);
            QTest::keyClick(window, Qt::Key_F9);
            QVERIFY(prop<bool>(fixture.settingsObject(), "sidePanelVisible"));
            QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
        }

        // A new window reads the file: the panel is open and shows the module that the user chose.
        UiFixture again(file);
        QVERIFY(again.load());
        QVERIFY(again.connectToServer());
        QObject *panel = again.window->property("contextDrawer").value<QObject *>();
        QTRY_VERIFY(panel->property("drawerOpen").toBool());
        QCOMPARE(panel->property("activeModule").value<QObject *>()->property("moduleId").toString(), QStringLiteral("nowplaying"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiNavigation test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uinavigation.moc"
