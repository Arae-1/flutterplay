// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the sort control of the lists. The tests use the real QML of the application with the fake server, on the offscreen platform.
// A test acts as the user does: keys in the box of the field and clicks on the button of the direction. No test uses a real server.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QAbstractItemModel>
#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;
#if ARAEPLAY_UI_RUST
namespace TestSortField = Testing::SortField;
#else
namespace TestSortField = Araeplay::SortField;
#endif

class TestUiSort : public QObject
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

    /// The first visible item with an object name.
    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    /// The first visible item with an object name in the page that is open. A page below it in the stack can show too, with its own control.
    static QQuickItem *itemOfPage(QQuickWindow *window, const QString &name)
    {
        auto *page = qobject_cast<QQuickItem *>(pageStack(window)->property("currentItem").value<QObject *>());
        if (!page) {
            return nullptr;
        }
        const auto items = itemsBelow(page);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static QObject *pageStack(QQuickWindow *window)
    {
        return window->property("pageStack").value<QObject *>();
    }

    static int depth(QQuickWindow *window)
    {
        return pageStack(window)->property("depth").toInt();
    }

    static QObject *currentPage(QQuickWindow *window)
    {
        return pageStack(window)->property("currentItem").value<QObject *>();
    }

    static bool openPage(QQuickWindow *window, const QString &page)
    {
        return QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page));
    }

    /// The model of a list. The test reads it through the base class and the invokable item(), as QML does: the Rust model is another class.
    static QAbstractItemModel *modelOf(QQuickItem *list)
    {
        return qobject_cast<QAbstractItemModel *>(list->property("model").value<QObject *>());
    }

    /// The list of the page that is open, found by its object name.
    static QQuickItem *listNamed(QQuickWindow *window, const char *name)
    {
        QObject *page = currentPage(window);
        return page ? page->findChild<QQuickItem *>(QString::fromLatin1(name)) : nullptr;
    }

    /// Give the box of the field the focus and press the key Down: the box goes to the next field, as it does for a user.
    static void nextField(QQuickWindow *window)
    {
        QQuickItem *box = itemOfPage(window, QStringLiteral("sortFieldBox"));
        QVERIFY(box);
        box->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Down);
    }

    static void toggleDirection(QQuickWindow *window)
    {
        QQuickItem *button = itemOfPage(window, QStringLiteral("sortDirectionButton"));
        QVERIFY(button);
        click(window, button);
    }

    static QString fieldText(QQuickWindow *window)
    {
        QQuickItem *box = itemOfPage(window, QStringLiteral("sortFieldBox"));
        return box ? box->property("currentText").toString() : QString();
    }

    /// The values of the property of the loaded rows of a list, from the records of the model.
    template<typename T, typename V>
    static QList<V> valuesOf(QQuickItem *list, V T::*member)
    {
        QList<V> values;
        QAbstractItemModel *model = modelOf(list);
        for (int row = 0; model && row < model->rowCount(); ++row) {
            values.append(invokeR<QVariant>(model, "item", row).value<T>().*member);
        }
        return values;
    }

    template<typename V>
    static bool isOrdered(const QList<V> &values, bool descending)
    {
        for (qsizetype i = 1; i < values.size(); ++i) {
            if (descending ? values.at(i - 1) < values.at(i) : values.at(i) < values.at(i - 1)) {
                return false;
            }
        }
        return true;
    }

    static int historySize(QQuickWindow *window)
    {
        return window->property("history").toList().size();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    /// The albums grid has the control. Each choice sorts the grid and goes to the settings. It makes no entry of the history.
    void theControlSortsTheAlbumsAndSavesTheChoice()
    {
        const QString file = configFile("albums");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            fixture.window->resize(1200, 800);
            QVERIFY(fixture.connectToServer());
            QVERIFY(fixture.activate());
            QQuickWindow *window = fixture.window;
            QVERIFY(openPage(window, QStringLiteral("AlbumsPage")));
            QQuickItem *grid = nullptr;
            QTRY_VERIFY((grid = itemNamed(window, QStringLiteral("albumGrid"))) != nullptr);
            QTRY_COMPARE(modelOf(grid)->rowCount(), 18);

            // The default order is the order that the grid had before: by name, from A to Z.
            QVERIFY(prop<SortSpec>(fixture.settingsObject(), "albumsSort").isEmpty());
            QCOMPARE(fieldText(window), QStringLiteral("Name"));
            QVERIFY(isOrdered(valuesOf(grid, &Album::name), false));
            const int historyBefore = historySize(window);
            const int depthBefore = depth(window);

            // Down: the field "artist".
            nextField(window);
            QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "albumsSort"), (SortSpec{TestSortField::Artist, false}));
            QCOMPARE(fieldText(window), QStringLiteral("Artist"));
            QTRY_VERIFY(isOrdered(valuesOf(grid, &Album::artistName), false));
            // Down: the field "year".
            nextField(window);
            QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "albumsSort"), (SortSpec{TestSortField::Year, false}));
            QTRY_VERIFY(isOrdered(valuesOf(grid, &Album::year), false));
            QCOMPARE(valuesOf(grid, &Album::year).first(), 1990);
            // The button of the direction.
            toggleDirection(window);
            QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "albumsSort"), (SortSpec{TestSortField::Year, true}));
            QTRY_VERIFY(isOrdered(valuesOf(grid, &Album::year), true));
            QCOMPARE(valuesOf(grid, &Album::year).first(), 1992);

            // A sort change is not a new place: no history entry, and the stack is as before.
            QCOMPARE(historySize(window), historyBefore);
            QCOMPARE(depth(window), depthBefore);
        }
        // A new run reads the file: the grid shows the saved order, and the control shows it.
        UiFixture again(file);
        QVERIFY(again.load());
        again.window->resize(1200, 800);
        QVERIFY(again.connectToServer());
        QVERIFY(openPage(again.window, QStringLiteral("AlbumsPage")));
        QQuickItem *grid = nullptr;
        QTRY_VERIFY((grid = itemNamed(again.window, QStringLiteral("albumGrid"))) != nullptr);
        QTRY_COMPARE(modelOf(grid)->rowCount(), 18);
        QCOMPARE(fieldText(again.window), QStringLiteral("Year"));
        QVERIFY(isOrdered(valuesOf(grid, &Album::year), true));
    }

    /// The albums of an artist start from the newest year. A saved field that this list does not offer gives the default order of the list.
    void theAlbumsOfAnArtistKeepTheirOwnDefault()
    {
        UiFixture fixture(configFile("artistalbums"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(QMetaObject::invokeMethod(window, "openArtist", Q_ARG(QString, QStringLiteral("ar1")), Q_ARG(QString, QStringLiteral("Artist 0001"))));
        QTRY_COMPARE(depth(window), 1 + 1);
        QQuickItem *grid = nullptr;
        QTRY_VERIFY((grid = itemOfPage(window, QStringLiteral("albumGrid"))) != nullptr);
        QTRY_COMPARE(modelOf(grid)->rowCount(), 3);
        QCOMPARE(fieldText(window), QStringLiteral("Year"));
        QVERIFY(isOrdered(valuesOf(grid, &Album::year), true));

        // The field "artist" is for the list of all albums. The list of one artist ignores it.
        setProp(fixture.settingsObject(), "albumsSort", QVariant::fromValue(SortSpec{TestSortField::Artist, false}));
        QTRY_COMPARE(fieldText(window), QStringLiteral("Year"));
        QVERIFY(isOrdered(valuesOf(grid, &Album::year), true));
        // A field that fits both lists applies to both.
        setProp(fixture.settingsObject(), "albumsSort", QVariant::fromValue(SortSpec{TestSortField::Name, true}));
        QTRY_COMPARE(fieldText(window), QStringLiteral("Name"));
        QTRY_VERIFY(isOrdered(valuesOf(grid, &Album::name), true));
    }

    /// A list of songs keeps the mark of a song when the order changes: the song is still marked and in view, in its new row.
    /// A play from the list uses the order that the list shows.
    void aSortChangeKeepsTheSongMarkAndThePlayOrder()
    {
        UiFixture fixture(configFile("mark"), 2, 1, 150);
        QVERIFY(fixture.load());
        fixture.window->resize(1000, 600);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(QMetaObject::invokeMethod(window, "openAlbum", Q_ARG(QString, QStringLiteral("al0-0")), Q_ARG(QString, QStringLiteral("Album")),
                                          Q_ARG(QString, QStringLiteral("s0-0-120"))));
        QTRY_COMPARE(depth(window), 2);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = listNamed(window, "songList")) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(list->property("markedSongId").toString(), QStringLiteral("s0-0-120"), 10'000);
        // The page of an album starts in the order of the album. The button of the field says so.
        QCOMPARE(fieldText(window), QStringLiteral("Album order"));
        QCOMPARE(list->property("currentIndex").toInt(), 120);

        // Down: the field "title". "Song 0000-0-120" is the 22nd song when the titles are sorted as text.
        nextField(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "songsSort"), (SortSpec{TestSortField::Title, false}));
        const auto rowOfMarked = [list]() {
            int row = -1;
            QMetaObject::invokeMethod(list, "rowOfSong", Q_RETURN_ARG(int, row), Q_ARG(QString, QStringLiteral("s0-0-120")));
            return row;
        };
        QTRY_VERIFY(rowOfMarked() >= 0);
        QVERIFY(rowOfMarked() != 120);
        QTRY_COMPARE(list->property("currentIndex").toInt(), rowOfMarked());
        QCOMPARE(list->property("markedSongId").toString(), QStringLiteral("s0-0-120"));
        QVERIFY(isOrdered(valuesOf(list, &Song::title), false));
        // The row is in view.
        QQuickItem *content = list->property("contentItem").value<QQuickItem *>();
        QVERIFY(content);
        QVERIFY(list->property("contentY").toReal() >= 0);

        // The direction: the song is still marked, and the first row is the last title. The mark lasts a short time, so the link marks the song again.
        QVERIFY(QMetaObject::invokeMethod(list, "reveal", Q_ARG(QString, QStringLiteral("s0-0-120"))));
        QTRY_COMPARE(list->property("markedSongId").toString(), QStringLiteral("s0-0-120"));
        toggleDirection(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "songsSort"), (SortSpec{TestSortField::Title, true}));
        QTRY_VERIFY(rowOfMarked() >= 0);
        QTRY_COMPARE(list->property("currentIndex").toInt(), rowOfMarked());
        QCOMPARE(list->property("markedSongId").toString(), QStringLiteral("s0-0-120"));
        QVERIFY(isOrdered(valuesOf(list, &Song::title), true));

        // A double click or Enter on a row plays the songs of the list in the order that it shows.
        QVERIFY(QMetaObject::invokeMethod(list, "playRow", Q_ARG(int, 0)));
        const QString firstShown = invokeR<QVariant>(modelOf(list), "item", 0).value<Song>().id;
        QTRY_COMPARE_WITH_TIMEOUT(prop<Song>(fixture.controllerObject(), "currentSong").id, firstShown, 10'000);
        const QString secondShown = invokeR<QVariant>(modelOf(list), "item", 1).value<Song>().id;
        QCOMPARE(invokeR<QVariant>(fixture.queueObject(), "item", 1).value<Song>().id, secondShown);

        // The list of all songs shares the choice with the page of the album. Its default is the title, and "Album order" is not one of its fields.
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QTRY_VERIFY((list = listNamed(window, "songList")) != nullptr);
        QTRY_VERIFY(modelOf(list)->rowCount() > 0);
        QCOMPARE(fieldText(window), QStringLiteral("Title"));
        QVERIFY(isOrdered(valuesOf(list, &Song::title), true));
    }

    /// The playlists, and the songs of a playlist: the order of the playlist is the only order in which a row is a position of the playlist.
    void thePlaylistsSortAndTheEditsNeedThePlaylistOrder()
    {
        UiFixture fixture(configFile("playlists"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, false)));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(window, QStringLiteral("myPlaylistList"))) != nullptr);
        QTRY_COMPARE(modelOf(list)->rowCount(), 2);
        // By name: "Empty" and then "Favourites mix".
        QCOMPARE(fieldText(window), QStringLiteral("Name"));
        QCOMPARE(valuesOf(list, &Playlist::id), (QStringList{QStringLiteral("p2"), QStringLiteral("p1")}));
        // Down: the song count. Then the direction.
        nextField(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "playlistsSort"), (SortSpec{TestSortField::Songs, false}));
        QCOMPARE(fieldText(window), QStringLiteral("Song count"));
        QTRY_COMPARE(valuesOf(list, &Playlist::id), (QStringList{QStringLiteral("p2"), QStringLiteral("p1")}));
        toggleDirection(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "playlistsSort"), (SortSpec{TestSortField::Songs, true}));
        QTRY_COMPARE(valuesOf(list, &Playlist::id), (QStringList{QStringLiteral("p1"), QStringLiteral("p2")}));

        // The songs of an own playlist: the playlist order lets the user move and remove rows.
        const QVariant properties = QVariantMap{{QStringLiteral("playlistId"), QStringLiteral("p1")}, {QStringLiteral("title"), QStringLiteral("Favourites mix")}};
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties)));
        QTRY_VERIFY((list = listNamed(window, "songList")) != nullptr);
        QTRY_COMPARE(modelOf(list)->rowCount(), 2);
        QTRY_VERIFY(list->property("editablePlaylist").toBool());
        QCOMPARE(fieldText(window), QStringLiteral("Playlist order"));
        QCOMPARE(valuesOf(list, &Song::id), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        // The songs sort by title. A row is then no position of the playlist, so the edits are off.
        nextField(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "songsSort"), (SortSpec{TestSortField::Title, false}));
        QTRY_VERIFY(!list->property("editablePlaylist").toBool());
        QTRY_COMPARE(valuesOf(list, &Song::id), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}));
        // The order of the playlist again: the edits are on.
        setProp(fixture.settingsObject(), "songsSort", QVariant::fromValue(SortSpec{}));
        QTRY_VERIFY(list->property("editablePlaylist").toBool());
        QTRY_COMPARE(valuesOf(list, &Song::id), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
    }

    /// The artists list and the three lists of the favorites have the control. Each tab of the favorites shows the fields of its own list.
    void theArtistsAndTheFavoritesShowTheFieldsOfTheirList()
    {
        UiFixture fixture(configFile("artists"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("ArtistsPage")));
        QTRY_VERIFY(itemOfPage(window, QStringLiteral("sortFieldBox")) != nullptr);
        QCOMPARE(itemOfPage(window, QStringLiteral("sortFieldBox"))->property("count").toInt(), 4);
        QCOMPARE(fieldText(window), QStringLiteral("Name"));
        toggleDirection(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "artistsSort"), (SortSpec{TestSortField::Name, true}));

        QVERIFY(openPage(window, QStringLiteral("FavoritesPage")));
        QTRY_VERIFY(itemOfPage(window, QStringLiteral("sortFieldBox")) != nullptr);
        // The tab of the albums: six fields. The saved order of the albums is the default, so it shows "Name".
        QCOMPARE(itemOfPage(window, QStringLiteral("sortFieldBox"))->property("count").toInt(), 6);
        QCOMPARE(fieldText(window), QStringLiteral("Name"));
        // The tab of the artists shows the saved order of the artists.
        QObject *page = currentPage(window);
        QQuickItem *tabs = page->findChild<QQuickItem *>(QStringLiteral("favoritesTabs"));
        QVERIFY(tabs);
        QVERIFY(tabs->setProperty("currentIndex", 1));
        QTRY_COMPARE(itemOfPage(window, QStringLiteral("sortFieldBox"))->property("count").toInt(), 4);
        QCOMPARE(itemOfPage(window, QStringLiteral("sortDirectionButton"))->property("text").toString(), QStringLiteral("Descending"));
        // The tab of the songs: eight fields, and the order is the title.
        QVERIFY(tabs->setProperty("currentIndex", 2));
        QTRY_COMPARE(itemOfPage(window, QStringLiteral("sortFieldBox"))->property("count").toInt(), 8);
        QCOMPARE(fieldText(window), QStringLiteral("Title"));
    }

    /// The songs of a search have the control. The order of the server is the default. A change sorts the songs and sends no new search.
    void theSongsOfASearchSort()
    {
        UiFixture fixture(configFile("search"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        invoke(fixture.searchObject(), "search", QStringLiteral("0001"));
        QVERIFY(openPage(window, QStringLiteral("SearchPage")));
#if ARAEPLAY_UI_RUST
        QTRY_COMPARE(prop<SearchEnums::State>(fixture.searchObject(), "state"), SearchEnums::Done);
#else
        QTRY_COMPARE(prop<Search::State>(fixture.searchObject(), "state"), Search::Done);
#endif
        QTRY_VERIFY(itemOfPage(window, QStringLiteral("sortFieldBox")) != nullptr);
        QCOMPARE(fieldText(window), QStringLiteral("Best match"));
        const int requests = fixture.server.hits(QStringLiteral("/rest/search3"));
        QStringList serverOrder;
        for (const QVariant &song : prop<QVariantList>(fixture.searchObject(), "songs")) {
            serverOrder.append(song.value<Song>().title);
        }
        QVERIFY(serverOrder.size() > 1);

        // Down: the field "title". Then the direction: the last title comes first.
        nextField(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "songsSort"), (SortSpec{TestSortField::Title, false}));
        QTRY_COMPARE(prop<SortSpec>(fixture.searchObject(), "songSort"), (SortSpec{TestSortField::Title, false}));
        toggleDirection(window);
        QTRY_COMPARE(prop<SortSpec>(fixture.searchObject(), "songSort"), (SortSpec{TestSortField::Title, true}));
        QStringList titles;
        for (const QVariant &song : prop<QVariantList>(fixture.searchObject(), "songs")) {
            titles.append(song.value<Song>().title);
        }
        QVERIFY(isOrdered(titles, true));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/search3")), requests);
        QCOMPARE(depth(window), 1);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSort test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uisort.moc"
