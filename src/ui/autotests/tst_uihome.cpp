// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the Home page. The tests use the real QML of the application with the fake server, on the offscreen platform.
// A test acts as the user does: clicks on the header of a row, on a tile, and on the buttons. No test uses a real server.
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

using namespace Flutterplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

class TestUiHome : public QObject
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

    /// The first item with an object name below an item. This also finds the items of a Repeater and of a ListView.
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

    static QObject *pageStack(QQuickWindow *window)
    {
        return window->property("pageStack").value<QObject *>();
    }

    static QQuickItem *currentPage(QQuickWindow *window)
    {
        return qobject_cast<QQuickItem *>(pageStack(window)->property("currentItem").value<QObject *>());
    }

    static QString sectionOf(QQuickWindow *window)
    {
        return window->property("currentSection").toString();
    }

    /// The row of the Home page for a type of list.
    static QQuickItem *row(QQuickWindow *window, const QString &kind)
    {
        QQuickItem *page = currentPage(window);
        return page ? itemNamed(page, QStringLiteral("homeRow-") + kind) : nullptr;
    }

    /// The albums of a row, as the ids that its model holds.
    static QStringList idsOfRow(QQuickItem *row)
    {
        QStringList ids;
        auto *model = row->property("albums").value<QAbstractItemModel *>();
        for (int i = 0; model && i < model->rowCount(); ++i) {
            ids.append(model->data(model->index(i, 0), Qt::UserRole + Album::staticMetaObject.indexOfProperty("id")).toString());
        }
        return ids;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static bool shows(QQuickItem *item)
    {
        return item && item->isVisible() && item->width() > 0 && item->height() > 0;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void theApplicationStartsOnTheHomePageAndRowsWithNoAlbumAreHidden()
    {
        UiFixture fixture(configFile("start"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        // The user played nothing, so the server gives no list for "recent" and "frequent".
        QVERIFY(fixture.connectToServer());
        QWindow *window = fixture.window;
        QTRY_COMPARE(sectionOf(fixture.window), QStringLiteral("HomePage"));
        QCOMPARE(window->property("title").toString(), QStringLiteral("flutterplay"));
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("newest"))));
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("random"))));
        QTRY_VERIFY(!shows(row(fixture.window, QStringLiteral("recent"))));
        QVERIFY(!shows(row(fixture.window, QStringLiteral("frequent"))));
        QVERIFY(row(fixture.window, QStringLiteral("newest"))->property("visible").toBool());
        // The newest album comes first.
        QCOMPARE(idsOfRow(row(fixture.window, QStringLiteral("newest"))).first(), QStringLiteral("al5-2"));
        QVERIFY(!shows(itemNamed(currentPage(fixture.window), QStringLiteral("homePlaceholder"))));
    }

    void aRowWithAlbumsShowsThemInTheOrderOfTheServer()
    {
        UiFixture fixture(configFile("rows"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.recentAlbumIds = {QStringLiteral("al3-1"), QStringLiteral("al0-2")};
        fixture.server.frequentAlbumIds = {QStringLiteral("al2-0")};
        QVERIFY(fixture.connectToServer());
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("recent"))));
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("frequent"))));
        QCOMPARE(idsOfRow(row(fixture.window, QStringLiteral("recent"))), (QStringList{QStringLiteral("al3-1"), QStringLiteral("al0-2")}));
        QCOMPARE(idsOfRow(row(fixture.window, QStringLiteral("frequent"))), (QStringList{QStringLiteral("al2-0")}));
        // One request for each type, with the size of the row.
        QVERIFY(fixture.server.albumListCalls.contains(QStringLiteral("recent 20 0")));
        QVERIFY(fixture.server.albumListCalls.contains(QStringLiteral("frequent 20 0")));
        QVERIFY(fixture.server.albumListCalls.contains(QStringLiteral("newest 20 0")));
        QVERIFY(fixture.server.albumListCalls.contains(QStringLiteral("random 20 0")));
    }

    void aClickOnATileOpensTheAlbum()
    {
        UiFixture fixture(configFile("tile"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.recentAlbumIds = {QStringLiteral("al3-1")};
        QVERIFY(fixture.connectToServer());
        QQuickItem *recent = nullptr;
        QTRY_VERIFY(shows(recent = row(fixture.window, QStringLiteral("recent"))));
        QQuickItem *list = itemNamed(recent, QStringLiteral("homeRowList"));
        QVERIFY(list);
        QQuickItem *tile = nullptr;
        QTRY_VERIFY((tile = list->childItems().isEmpty() ? nullptr : itemNamed(list, QStringLiteral("albumArtistLink"))) != nullptr);
        // A click on the cover, above the link of the artist, opens the album.
        const QPoint point = tile->mapToScene(QPointF(tile->width() / 2, -tile->height() * 3)).toPoint();
        QTest::mouseClick(fixture.window, Qt::LeftButton, Qt::NoModifier, point);
        QTRY_COMPARE(pageStack(fixture.window)->property("depth").toInt(), 2);
        QCOMPARE(currentPage(fixture.window)->property("albumId").toString(), QStringLiteral("al3-1"));
        // The section stays "Home", and the way back shows the page again.
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("HomePage"));
    }

    void theHeaderOfAnOrderedRowOpensTheAlbumsInThatOrder()
    {
        UiFixture fixture(configFile("header"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.frequentAlbumIds = {QStringLiteral("al1-1")};
        QVERIFY(fixture.connectToServer());
        QQuickItem *frequent = nullptr;
        QTRY_VERIFY(shows(frequent = row(fixture.window, QStringLiteral("frequent"))));
        click(fixture.window, itemNamed(frequent, QStringLiteral("homeRowHeader")));
        QTRY_COMPARE(sectionOf(fixture.window), QStringLiteral("AlbumsPage"));
        const SortSpec sort = prop<SortSpec>(fixture.settingsObject(), "albumsSort");
        QCOMPARE(sort.field, QStringLiteral("plays"));
        QVERIFY(sort.descending);

        // The row of the last played albums has no matching order, so its title is no button. The Discover row is no button either.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "goHome"));
        QTRY_COMPARE(sectionOf(fixture.window), QStringLiteral("HomePage"));
        QQuickItem *newest = nullptr;
        QTRY_VERIFY(shows(newest = row(fixture.window, QStringLiteral("newest"))));
        QVERIFY(shows(itemNamed(newest, QStringLiteral("homeRowHeader"))));
        QQuickItem *discover = row(fixture.window, QStringLiteral("random"));
        QVERIFY(discover);
        QVERIFY(!shows(itemNamed(discover, QStringLiteral("homeRowHeader"))));
        QVERIFY(shows(itemNamed(discover, QStringLiteral("homeRowTitle"))));
    }

    void theRefreshButtonOfDiscoverAsksForOtherAlbums()
    {
        UiFixture fixture(configFile("discover"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QQuickItem *discover = nullptr;
        QTRY_VERIFY(shows(discover = row(fixture.window, QStringLiteral("random"))));
        QTRY_COMPARE(idsOfRow(discover).size(), 18);
        const QStringList before = idsOfRow(discover);
        // Only the Discover row has the button.
        QVERIFY(!shows(itemNamed(row(fixture.window, QStringLiteral("newest")), QStringLiteral("homeRowRefresh"))));
        QQuickItem *button = itemNamed(discover, QStringLiteral("homeRowRefresh"));
        QVERIFY(shows(button));
        QVERIFY(button->isEnabled());
        click(fixture.window, button);
        QTRY_VERIFY(idsOfRow(discover) != before);
        QCOMPARE(idsOfRow(discover).size(), 18);
    }

    void offlineModeSendsNoRequestAndShowsWhatIsReady()
    {
        UiFixture fixture(configFile("offline"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.recentAlbumIds = {QStringLiteral("al3-1")};
        QVERIFY(fixture.connectToServer());
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("recent"))));
        QTRY_VERIFY(shows(row(fixture.window, QStringLiteral("random"))));

        const int calls = fixture.server.albumListCalls.size();
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        // No album is pinned, so no album is ready offline. The page says it, and the rows are gone.
        QTRY_VERIFY(!shows(row(fixture.window, QStringLiteral("recent"))));
        QTRY_VERIFY(!shows(row(fixture.window, QStringLiteral("random"))));
        QQuickItem *placeholder = nullptr;
        QTRY_VERIFY(shows(placeholder = itemNamed(currentPage(fixture.window), QStringLiteral("homePlaceholder"))));
        // The refresh action is off. A new visit of the page asks for nothing.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("GenresPage"))));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "goHome"));
        QTRY_COMPARE(sectionOf(fixture.window), QStringLiteral("HomePage"));
        QTest::qWait(300);
        QCOMPARE(fixture.server.albumListCalls.size(), calls);
    }

    void theSidebarHasTheEntryAndTheHomeButtonShowsThePage()
    {
        UiFixture fixture(configFile("sidebar"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("ArtistsPage"));
        QQuickItem *home = itemNamed(fixture.window->contentItem(), QStringLiteral("homeButton"));
        QVERIFY(home);
        click(fixture.window, home);
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("HomePage"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiHome test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uihome.moc"
