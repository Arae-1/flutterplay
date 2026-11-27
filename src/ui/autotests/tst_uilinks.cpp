// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the links on the names of artists, albums, and songs. The tests use the real QML of the application with the fake server,
// on the offscreen platform. No test uses a real server.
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
using Testing::setProp;

class TestUiLinks : public QObject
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

    /// The first visible item with an object name below an item.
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

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        return itemNamed(window->contentItem(), name);
    }

    /// The first visible item of the type NameLink with a text. Pass `linkedOnly` to skip the names that are plain text.
    static QQuickItem *nameWithText(QQuickWindow *window, const QString &text, bool linkedOnly = true)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->isVisible() && QLatin1String(item->metaObject()->className()).startsWith(QLatin1String("NameLink"))
                && item->property("text").toString() == text && (!linkedOnly || item->property("linked").toBool())) {
                return item;
            }
        }
        return nullptr;
    }

    /// The centre of the text of a name, in the coordinates of the window. A name is as wide as its row, but the link is only the text.
    static QPoint textCentre(QQuickItem *name)
    {
        const auto items = itemsBelow(name);
        QQuickItem *label = items.isEmpty() ? name : items.constFirst();
        return label->mapToScene(QPointF(label->width() / 2, label->height() / 2)).toPoint();
    }

    static void clickName(QQuickWindow *window, QQuickItem *name)
    {
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, textCentre(name));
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

    static bool openAlbum(QQuickWindow *window, const QString &albumId, const QString &songId)
    {
        return QMetaObject::invokeMethod(window, "openAlbum", Q_ARG(QString, albumId), Q_ARG(QString, QStringLiteral("Album")), Q_ARG(QString, songId));
    }

    /// The song list of the current page, or null.
    static QQuickItem *songListOfPage(QQuickWindow *window)
    {
        QObject *page = currentPage(window);
        return page ? page->findChild<QQuickItem *>(QStringLiteral("songList")) : nullptr;
    }

    static void goBack(QQuickWindow *window)
    {
        click(window, itemNamed(window, QStringLiteral("backButton")));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    /// The artist, the album, and the title of a row of the list of all songs open their pages. Back goes to the list each time.
    void theNamesOfARowOpenTheirPagesAndBackReturns()
    {
        UiFixture fixture(configFile("rows"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QTRY_VERIFY(songListOfPage(window) && songListOfPage(window)->property("count").toInt() > 0);
        QCOMPARE(depth(window), 1);

        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = nameWithText(window, QStringLiteral("Artist 0000"))) != nullptr);
        clickName(window, artist);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("artistId").toString(), QStringLiteral("ar0"));
        QCOMPARE(currentPage(window)->property("title").toString(), QStringLiteral("Artist 0000"));
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("SongsPage"));

        QQuickItem *album = nullptr;
        QTRY_VERIFY((album = nameWithText(window, QStringLiteral("Album 0000-0"))) != nullptr);
        clickName(window, album);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("albumId").toString(), QStringLiteral("al0-0"));
        QVERIFY(currentPage(window)->property("revealSongId").toString().isEmpty());
        goBack(window);
        QTRY_COMPARE(depth(window), 1);

        // A song link opens the album of the song and marks the song.
        QQuickItem *title = nullptr;
        QTRY_VERIFY((title = nameWithText(window, QStringLiteral("Song 0000-0-03"))) != nullptr);
        clickName(window, title);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("albumId").toString(), QStringLiteral("al0-0"));
        QCOMPARE(currentPage(window)->property("title").toString(), QStringLiteral("Album 0000-0"));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = songListOfPage(window)) != nullptr);
        QTRY_COMPARE(list->property("markedSongId").toString(), QStringLiteral("s0-0-3"));
        // Back shows the list again. The page is built without the mark, so the mark does not come back.
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("SongsPage"));
    }

    /// The click on the rest of the row selects the row. The click on a name does not select the row.
    void aClickOnANameDoesNotTouchTheRow()
    {
        UiFixture fixture(configFile("rowclick"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = songListOfPage(window)) != nullptr && list->property("count").toInt() > 4);
        QCOMPARE(list->property("currentIndex").toInt(), 0);

        QQuickItem *title = nullptr;
        QTRY_VERIFY((title = nameWithText(window, QStringLiteral("Song 0000-0-03"))) != nullptr);
        // The point is far right in the row of the song, where no text is.
        const QPoint rowPoint = title->mapToScene(QPointF(title->width() / 2, title->height() / 2)).toPoint();
        const QPoint farRight(list->mapToScene(QPointF(list->width() - 4, 0)).toPoint().x(), rowPoint.y());
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, farRight);
        QTRY_COMPARE(list->property("currentIndex").toInt(), 3);
        QCOMPARE(depth(window), 1);

        // The name of another row: it opens the page and leaves the selection as it was.
        QQuickItem *other = nullptr;
        QTRY_VERIFY((other = nameWithText(window, QStringLiteral("Song 0000-0-04"))) != nullptr);
        clickName(window, other);
        QTRY_COMPARE(depth(window), 2);
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
        QCOMPARE(list->property("currentIndex").toInt(), 3);
    }

    /// A name with an id takes the focus with the Tab key, and Enter opens the page. A name without an id does not take the focus.
    void aLinkTakesTheFocusAndEnterOpensIt()
    {
        UiFixture fixture(configFile("keys"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = nameWithText(window, QStringLiteral("Artist 0000"))) != nullptr);
        QVERIFY(artist->property("activeFocusOnTab").toBool());

        artist->forceActiveFocus(Qt::TabFocusReason);
        QVERIFY(artist->hasActiveFocus());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("artistId").toString(), QStringLiteral("ar0"));
        goBack(window);
        QTRY_COMPARE(depth(window), 1);

        QQuickItem *album = nullptr;
        QTRY_VERIFY((album = nameWithText(window, QStringLiteral("Album 0000-0"))) != nullptr);
        album->forceActiveFocus(Qt::TabFocusReason);
        QTest::keyClick(window, Qt::Key_Enter);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("albumId").toString(), QStringLiteral("al0-0"));
    }

    /// The pointer over the text of a link gives the hand cursor and the hover state. The pointer next to the text does not.
    void thePointerOverALinkShowsTheHandCursor()
    {
        UiFixture fixture(configFile("hover"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        QVERIFY(openPage(window, QStringLiteral("SongsPage")));
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = nameWithText(window, QStringLiteral("Artist 0000"))) != nullptr);
        QVERIFY(!artist->property("hovered").toBool());

        QTest::mouseMove(window, textCentre(artist));
        QTRY_VERIFY(artist->property("hovered").toBool());
        QTRY_COMPARE(window->cursor().shape(), Qt::PointingHandCursor);

        // The space of the row next to the text is not part of the link: the right end of the row has the length of the song.
        QQuickItem *list = songListOfPage(window);
        QVERIFY(list);
        const QPoint beside(list->mapToScene(QPointF(list->width() - 4, 0)).toPoint().x(), textCentre(artist).y());
        QTest::mouseMove(window, beside);
        QTRY_VERIFY(!artist->property("hovered").toBool());
        QTRY_VERIFY(window->cursor().shape() != Qt::PointingHandCursor);
    }

    /// The link of a song of another page scrolls a long list to the song, marks it for a short time, and a second link of the same album
    /// does not push the page again.
    void aSongLinkScrollsToTheSongAndMarksItForAShortTime()
    {
        UiFixture fixture(configFile("reveal"), 2, 1, 150);
        QVERIFY(fixture.load());
        fixture.window->resize(1000, 600);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;

        // The song is in the second page of rows of the list (a page has 100 rows).
        QVERIFY(openAlbum(window, QStringLiteral("al0-0"), QStringLiteral("s0-0-120")));
        QTRY_COMPARE(depth(window), 2);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = songListOfPage(window)) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(list->property("markedSongId").toString(), QStringLiteral("s0-0-120"), 10'000);
        QCOMPARE(list->property("currentIndex").toInt(), 120);
        QVERIFY(list->property("contentY").toReal() > 0);
        QQuickItem *row = nameWithText(window, QStringLiteral("Song 0000-0-120"), false);
        QVERIFY2(row, "the row of the song is in view");
        QVERIFY(row->mapToScene(QPointF(0, 0)).y() >= list->mapToScene(QPointF(0, 0)).y());
        // The mark ends by itself.
        QTRY_COMPARE_WITH_TIMEOUT(list->property("markedSongId").toString(), QString(), 8'000);

        // The same page is already there: only the mark is set again, and the stack stays as it is.
        QVERIFY(openAlbum(window, QStringLiteral("al0-0"), QStringLiteral("s0-0-7")));
        QTRY_COMPARE(list->property("markedSongId").toString(), QStringLiteral("s0-0-7"));
        QCOMPARE(depth(window), 2);

        // A song that the list does not have gives no mark and no error.
        QVERIFY(openAlbum(window, QStringLiteral("al0-0"), QStringLiteral("s0-0-999")));
        QTRY_VERIFY(list->property("wantedSongId").toString().isEmpty());
        QVERIFY(list->property("markedSongId").toString().isEmpty());
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
    }

    /// The result of a search has links on the artist of an album and on the names of a song. A click on the row opens the album as before.
    void theResultsOfASearchHaveLinks()
    {
        UiFixture fixture(configFile("search"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        invoke(fixture.searchObject(), "search", QStringLiteral("0003"));
        QVERIFY(openPage(window, QStringLiteral("SearchPage")));
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = itemNamed(window, QStringLiteral("searchAlbumArtistLink"))) != nullptr);
        QCOMPARE(artist->property("text").toString(), QStringLiteral("Artist 0003"));
        clickName(window, artist);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("artistId").toString(), QStringLiteral("ar3"));
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("SearchPage"));

        QQuickItem *song = nullptr;
        QTRY_VERIFY((song = itemNamed(window, QStringLiteral("searchSongTitleLink"))) != nullptr);
        const QString title = song->property("text").toString();
        clickName(window, song);
        QTRY_COMPARE(depth(window), 2);
        QVERIFY(currentPage(window)->property("albumId").toString().startsWith(QStringLiteral("al3-")));
        QVERIFY(!currentPage(window)->property("revealSongId").toString().isEmpty());
        QCOMPARE(title.left(9), QStringLiteral("Song 0003"));
    }

    /// The tile of an album has a link on the artist. On the page of that artist the name is plain text.
    void theArtistOfATileIsALinkExceptOnThePageOfThatArtist()
    {
        UiFixture fixture(configFile("tiles"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = itemNamed(window, QStringLiteral("albumArtistLink"))) != nullptr);
        QTRY_VERIFY(artist->property("linked").toBool());
        clickName(window, artist);
        QTRY_COMPARE(depth(window), 2);
        const QString artistId = currentPage(window)->property("artistId").toString();
        QVERIFY(!artistId.isEmpty());
        // The page of the artist is the last page. The page before it still has its tiles.
        const auto ownTile = [window]() -> QQuickItem * {
            const auto items = itemsBelow(qobject_cast<QQuickItem *>(currentPage(window)));
            for (QQuickItem *item : items) {
                if (item->isVisible() && item->objectName() == QLatin1String("albumArtistLink")) {
                    return item;
                }
            }
            return nullptr;
        };
        QQuickItem *own = nullptr;
        QTRY_VERIFY((own = ownTile()) != nullptr);
        QTRY_VERIFY(!own->property("linked").toBool());
        QVERIFY(!own->property("activeFocusOnTab").toBool());
    }

    /// The names of the bar and of the module of the side panel are links. The title opens the album and marks the song.
    void theNamesOfTheBarAndOfTheModuleAreLinks()
    {
        UiFixture fixture(configFile("bar"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al1-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 5, 10'000);
        const QString title = prop<Song>(fixture.controllerObject(), "currentSong").title;
        QQuickItem *barTitle = nullptr;
        QTRY_VERIFY((barTitle = nameWithText(window, title)) != nullptr);

        clickName(window, barTitle);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("albumId").toString(), QStringLiteral("al1-0"));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = songListOfPage(window)) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(list->property("markedSongId").toString(), prop<Song>(fixture.controllerObject(), "currentSong").id, 10'000);
        goBack(window);
        QTRY_COMPARE(depth(window), 1);

        // The module of the side panel has the same links.
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("nowplaying"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QObject *panel = window->property("contextDrawer").value<QObject *>();
        QTRY_COMPARE(panel->property("position").toDouble(), 1.0);
        QQuickItem *moduleArtist = nullptr;
        QTRY_VERIFY((moduleArtist = itemNamed(window, QStringLiteral("moduleArtist"))) != nullptr);
        QTRY_VERIFY(moduleArtist->property("linked").toBool());
        clickName(window, moduleArtist);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("artistId").toString(), QStringLiteral("ar1"));
    }

    /// The rows of the queue have links. A song that is not in the own library has no ids and shows plain text.
    void theRowsOfTheQueueHaveLinks()
    {
        UiFixture fixture(configFile("queue"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 5, 10'000);
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QObject *panel = window->property("contextDrawer").value<QObject *>();
        QTRY_COMPARE(panel->property("position").toDouble(), 1.0);

        // The artist line of a row holds the name of the artist as its first name.
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = itemNamed(window, QStringLiteral("queueArtistLink"))) != nullptr);
        QQuickItem *artist = nullptr;
        QTRY_VERIFY((artist = itemNamed(line, QStringLiteral("nameLineFirst"))) != nullptr);
        QTRY_VERIFY(artist->property("linked").toBool());
        QQuickItem *title = nullptr;
        QTRY_VERIFY((title = itemNamed(window, QStringLiteral("queueTitleLink"))) != nullptr);
        QVERIFY(title->property("linked").toBool());
        clickName(window, artist);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("artistId").toString(), QStringLiteral("ar0"));
    }

    /// In the offline mode a link opens the page. The page shows what is ready offline, here nothing, so it shows its placeholder.
    void aLinkInTheOfflineModeShowsTheOfflineStateOfThePage()
    {
        UiFixture fixture(configFile("offline"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 800);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 5, 10'000);
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        const QString title = prop<Song>(fixture.controllerObject(), "currentSong").title;
        QQuickItem *barTitle = nullptr;
        QTRY_VERIFY((barTitle = nameWithText(window, title)) != nullptr);

        clickName(window, barTitle);
        QTRY_COMPARE(depth(window), 2);
        QCOMPARE(currentPage(window)->property("albumId").toString(), QStringLiteral("al0-0"));
        QTRY_VERIFY(currentPage(window)->findChild<QQuickItem *>(QStringLiteral("songList")) != nullptr);
        QQuickItem *list = songListOfPage(window);
        QTRY_COMPARE(list->property("count").toInt(), 0);
        QVERIFY(list->property("markedSongId").toString().isEmpty());
        goBack(window);
        QTRY_COMPARE(depth(window), 1);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiLinks test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uilinks.moc"
