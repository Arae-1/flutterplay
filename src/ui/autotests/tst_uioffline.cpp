// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the offline interface: the menu items, the page action, and the folder dialog of the first pin.
// The tests use the fake server and temporary folders only.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QImage>
#include <QIcon>
#include <QJSValue>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTest>

#include <clocale>

using namespace Araeplay;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
const QString kAlbum = QStringLiteral("al0-0");
const QString kOtherAlbum = QStringLiteral("al0-1");
const QString kSong = QStringLiteral("s1-0-0");
/// A song in the first rows of the list of all songs.
const QString kFirstSong = QStringLiteral("s0-0-1");
const QString kPlaylist = QStringLiteral("p1");

QList<QQuickItem *> itemsBelow(QQuickItem *root)
{
    QList<QQuickItem *> items;
    for (QQuickItem *child : root->childItems()) {
        items.append(child);
        items.append(itemsBelow(child));
    }
    return items;
}

/// Find a visible item with an object name first, or any item with that name when none is visible.
QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
{
    const auto items = itemsBelow(window->contentItem());
    for (QQuickItem *item : items) {
        if (item->objectName() == name && item->isVisible()) {
            return item;
        }
    }
    for (QQuickItem *item : items) {
        if (item->objectName() == name) {
            return item;
        }
    }
    return nullptr;
}

/// Find an item of a menu by object name.
QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
{
    const QJSValue find = engine.evaluate(QStringLiteral(
        "(function(menu, name) {"
        "  for (var i = 0; i < menu.count; ++i) {"
        "    var item = menu.itemAt(i);"
        "    if (item.objectName === name) { return item; }"
        "  }"
        "  return null;"
        "})"));
    return find.call({engine.newQObject(menu), name}).toQObject();
}

/// The dialog of the first folder choice.
QObject *folderDialog(UiFixture &fixture)
{
    return fixture.window->findChild<QObject *>(QStringLiteral("offlineFolderDialog"));
}

QObject *footerAction(QObject *dialog, const QString &name)
{
    return dialog->findChild<QObject *>(name);
}

/// All visible items with an object name.
QList<QQuickItem *> visibleItemsNamed(QQuickWindow *window, const QString &name)
{
    QList<QQuickItem *> result;
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->objectName() == name && item->isVisible()) {
            result.append(item);
        }
    }
    return result;
}

/// All items with an object name, also the hidden ones.
QList<QQuickItem *> itemsNamed(QQuickWindow *window, const QString &name)
{
    QList<QQuickItem *> result;
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->objectName() == name) {
            result.append(item);
        }
    }
    return result;
}

void saveImage(QQuickWindow *window, const QString &name)
{
    const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
    if (directory.isEmpty()) {
        return;
    }
    // Wait for the images and the icons.
    QTest::qWait(700);
    QDir().mkpath(directory);
    const QImage image = window->grabWindow();
    QVERIFY2(!image.isNull(), qPrintable(name));
    QVERIFY(image.save(QDir(directory).filePath(name + QStringLiteral(".png"))));
}

/// Choose the folder and wait until all files of the pins are on the disk.
bool pinAndWait(UiFixture &fixture, OfflineController::Kind kind, const QString &id)
{
    OfflineController *controller = fixture.offlineController.get();
    if (!controller->storageChosen()) {
        controller->confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        if (!QTest::qWaitFor([controller]() { return controller->storageChosen(); }, 5'000)) {
            return false;
        }
    }
    controller->setPinned(kind, id, id, true);
    return QTest::qWaitFor(
        [controller, kind, id]() {
            return controller->isPinned(kind, id) && controller->hasPins() && controller->waitingCount() == 0
                && (kind == OfflineController::Song ? controller->songState(id) == OfflineController::Ready
                    : kind == OfflineController::Album ? controller->albumState(id) == OfflineController::Ready
                                                      : controller->playlistState(id) == OfflineController::Ready);
        },
        30'000);
}
} // namespace

class TestUiOffline : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    /// Make the fixture ready: the fake server serves the files, and the disk has room.
    static bool prepare(UiFixture &fixture)
    {
        fixture.server.serveSongFiles = true;
        fixture.offline.downloader()->setFreeSpaceFunction([](const QString &) {
            return kPlentyOfSpace;
        });
        return fixture.load() && fixture.connectToServer() && fixture.activate();
    }

    /// Open the menu of the album grid for an album. Return the item "Available offline".
    static QObject *openAlbumMenu(UiFixture &fixture, const QString &albumId, QObject **menuOut = nullptr)
    {
        QQuickItem *grid = itemNamed(fixture.window, QStringLiteral("albumGrid"));
        QObject *menu = grid ? grid->findChild<QObject *>(QStringLiteral("albumMenu")) : nullptr;
        if (!menu) {
            return nullptr;
        }
        menu->setProperty("albumId", albumId);
        menu->setProperty("album", QVariantMap{{QStringLiteral("name"), albumId}});
        if (menuOut) {
            *menuOut = menu;
        }
        QMetaObject::invokeMethod(menu, "popup");
        return menuItemNamed(fixture.engine, menu, QStringLiteral("offlineMenuItem"));
    }

    static void closeMenu(QObject *menu)
    {
        QMetaObject::invokeMethod(menu, "close");
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    // Case 2: the album menu, the folder dialog, and the confirmation.
    void albumMenuOpensTheFolderDialogAndTheConfirmationPins()
    {
        UiFixture fixture(configFile("album"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("albumGrid")) != nullptr);

        QObject *menu = nullptr;
        QObject *item = nullptr;
        QTRY_VERIFY((item = openAlbumMenu(fixture, kAlbum, &menu)) != nullptr);
        QVERIFY(item->property("enabled").toBool());
        QVERIFY(!item->property("checked").toBool());
        QCOMPARE(item->property("text").toString(), QStringLiteral("Available offline"));

        QSignalSpy needed(fixture.offlineController.get(), &OfflineController::folderChoiceNeeded);
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE(needed.count(), 1);
        QObject *dialog = folderDialog(fixture);
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        // No pin exists before the user chooses the folder.
        QVERIFY(!fixture.offlineController->storageChosen());
        QVERIFY(!fixture.offlineController->hasPins());
        // The dialog sets the folder when it has opened.
        QTRY_VERIFY(!dialog->property("directory").toString().isEmpty());
        QCOMPARE(dialog->property("directory").toString(), fixture.offlineController->storageDirectory());

        QObject *confirm = footerAction(dialog, QStringLiteral("offlineFolderConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(confirm->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(fixture.offlineController->storageChosen());
        QTRY_VERIFY(fixture.offlineController->isPinned(OfflineController::Album, kAlbum));
        QTRY_VERIFY(fixture.offlineController->hasPins());

        // The next open of the menu shows the check mark.
        closeMenu(menu);
        QObject *again = nullptr;
        QTRY_VERIFY((again = openAlbumMenu(fixture, kAlbum)) != nullptr);
        QTRY_VERIFY(again->property("checked").toBool());
        closeMenu(menu);
    }

    // Case 2: Cancel leaves no pin.
    void cancelOfTheFolderDialogLeavesNoPin()
    {
        UiFixture fixture(configFile("cancel"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("albumGrid")) != nullptr);

        QObject *menu = nullptr;
        QObject *item = nullptr;
        QTRY_VERIFY((item = openAlbumMenu(fixture, kOtherAlbum, &menu)) != nullptr);
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QObject *dialog = folderDialog(fixture);
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QVERIFY(!fixture.offlineController->storageChosen());
        QVERIFY(!fixture.offlineController->isPinned(OfflineController::Album, kOtherAlbum));
        QVERIFY(!fixture.offlineController->hasPins());
        closeMenu(menu);
        QObject *again = nullptr;
        QTRY_VERIFY((again = openAlbumMenu(fixture, kOtherAlbum)) != nullptr);
        QVERIFY(!again->property("checked").toBool());
        closeMenu(menu);
    }

    // Case 3: the song menu and the playlist menu have the item, and the check mark follows the pin.
    void songMenuAndPlaylistMenuHaveTheItemAndFollowThePin()
    {
        UiFixture fixture(configFile("menus"));
        QVERIFY(prepare(fixture));
        // The folder is chosen, so a pin starts at once.
        fixture.offlineController->confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(fixture.offlineController->storageChosen());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("songList"))) != nullptr);
        QObject *songMenu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(songMenu);

        Song song;
        song.id = kSong;
        song.title = QStringLiteral("Pinned song");
        QVERIFY(QMetaObject::invokeMethod(songMenu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));
        QObject *songItem = menuItemNamed(fixture.engine, songMenu, QStringLiteral("offlineMenuItem"));
        QVERIFY(songItem);
        QVERIFY(songItem->property("visible").toBool());
        QVERIFY(!songItem->property("checked").toBool());

        QVERIFY(QMetaObject::invokeMethod(songItem, "triggered"));
        QTRY_VERIFY(fixture.offlineController->isPinned(OfflineController::Song, kSong));
        QTRY_VERIFY(songItem->property("checked").toBool());
        // A second click removes the pin, and the check mark goes away.
        QVERIFY(QMetaObject::invokeMethod(songItem, "triggered"));
        QTRY_VERIFY(!fixture.offlineController->isPinned(OfflineController::Song, kSong));
        QTRY_VERIFY(!songItem->property("checked").toBool());
        closeMenu(songMenu);

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPlaylistsPage", Q_ARG(bool, false)));
        QQuickItem *playlists = nullptr;
        QTRY_VERIFY((playlists = itemNamed(fixture.window, QStringLiteral("myPlaylistList"))) != nullptr);
        QObject *playlistMenu = playlists->findChild<QObject *>(QStringLiteral("playlistMenu"));
        QVERIFY(playlistMenu);
        playlistMenu->setProperty("playlistId", kPlaylist);
        playlistMenu->setProperty("playlistName", QStringLiteral("Favourites mix"));
        QVERIFY(QMetaObject::invokeMethod(playlistMenu, "popup"));
        QObject *playlistItem = menuItemNamed(fixture.engine, playlistMenu, QStringLiteral("offlineMenuItem"));
        QVERIFY(playlistItem);
        QVERIFY(!playlistItem->property("checked").toBool());
        fixture.offlineController->setPinned(OfflineController::Playlist, kPlaylist, QStringLiteral("Favourites mix"), true);
        QTRY_VERIFY(playlistItem->property("checked").toBool());
        closeMenu(playlistMenu);
    }

    // Case 4: the page action of an album page.
    void pageActionIsCheckedForAPinnedAlbumAndAClickRemovesThePin()
    {
        UiFixture fixture(configFile("action"));
        QVERIFY(prepare(fixture));
        fixture.offlineController->confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(fixture.offlineController->storageChosen());
        fixture.offlineController->setPinned(OfflineController::Album, kAlbum, kAlbum, true);
        QTRY_VERIFY(fixture.offlineController->hasPins());

        const QVariantMap properties{{QStringLiteral("albumId"), kAlbum}, {QStringLiteral("title"), kAlbum}};
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties)));
        QObject *page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *action = page->findChild<QObject *>(QStringLiteral("offlineAction"));
        QVERIFY(action);
        QVERIFY(action->property("visible").toBool());
        QTRY_VERIFY(action->property("checked").toBool());

        QVERIFY(QMetaObject::invokeMethod(action, "trigger"));
        QTRY_VERIFY(!fixture.offlineController->isPinned(OfflineController::Album, kAlbum));
        QTRY_VERIFY(!action->property("checked").toBool());
    }

    // Case 4: a genre page and the page of all songs do not show the action.
    void pageActionIsHiddenOnThePageOfAllSongs()
    {
        UiFixture fixture(configFile("allsongs"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QObject *page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *action = page->findChild<QObject *>(QStringLiteral("offlineAction"));
        QVERIFY(action);
        QVERIFY(!action->property("visible").toBool());
    }

    // Case 5: a failed pin. The check mark goes back to off, and the message for the passive notification comes.
    void failedPinUnchecksTheItemAndSendsAMessage()
    {
        UiFixture fixture(configFile("failed"));
        QVERIFY(prepare(fixture));
        fixture.offlineController->confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(fixture.offlineController->storageChosen());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("songList"))) != nullptr);
        QObject *songMenu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(songMenu);
        Song song;
        song.id = kSong;
        song.title = QStringLiteral("Lost song");
        QVERIFY(QMetaObject::invokeMethod(songMenu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));
        QObject *item = menuItemNamed(fixture.engine, songMenu, QStringLiteral("offlineMenuItem"));
        QVERIFY(item);

        // The server does not have the song any more: the pin fails with "not found".
        fixture.server.removedSongs.insert(kSong);
        QSignalSpy messages(fixture.offlineController.get(), &OfflineController::message);
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE(messages.count(), 1);
        QVERIFY(messages.constFirst().constFirst().toString().contains(QStringLiteral("Lost song")));
        QTRY_VERIFY(!fixture.offlineController->isPinned(OfflineController::Song, kSong));
        QTRY_VERIFY(!item->property("checked").toBool());
        QVERIFY(!fixture.offlineController->hasPins());
        closeMenu(songMenu);
    }

    // Commit 6: the badge on the album tile follows the pin.
    void albumTileShowsABadgeForAPinnedAlbum()
    {
        UiFixture fixture(configFile("badge"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("albumGrid")) != nullptr);
        QTRY_VERIFY(!itemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());
        // No pin: no badge.
        QVERIFY(visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());

        QVERIFY(pinAndWait(fixture, OfflineController::Album, kAlbum));
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).size(), 1);
        QQuickItem *badge = visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).constFirst();
        QTRY_COMPARE(badge->property("itemState").toInt(), int(OfflineController::Ready));
        QCOMPARE(badge->property("source").toString(), QStringLiteral("state-ok"));
        QVERIFY(!badge->property("stateText").toString().isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-album-badge"));

        fixture.offlineController->setPinned(OfflineController::Album, kAlbum, kAlbum, false);
        QTRY_VERIFY(visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());
    }

    // Commit 6: the state icon of a song row, in one column for all rows.
    void songRowShowsTheStateOfAPinnedSong()
    {
        UiFixture fixture(configFile("songicon"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("songList"))) != nullptr);
        QTRY_VERIFY(!itemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty() || list->property("count").toInt() > 0);
        // No pin: the column is not there.
        QVERIFY(visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty());

        QVERIFY(pinAndWait(fixture, OfflineController::Song, kFirstSong));
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty());
        // Only the pinned song shows an icon. The other rows keep the empty column.
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).size(), 1);
        QQuickItem *icon = visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).constFirst();
        QCOMPARE(icon->property("songId").toString(), kFirstSong);
        QTRY_COMPARE(icon->property("itemState").toInt(), int(OfflineController::Ready));
        saveImage(fixture.window, QStringLiteral("offline-song-icon"));
    }

    // Commit 6: the state icon of a playlist row.
    void playlistRowShowsTheStateOfAPinnedPlaylist()
    {
        UiFixture fixture(configFile("playlisticon"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPlaylistsPage", Q_ARG(bool, false)));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("myPlaylistList"))) != nullptr);
        QTRY_COMPARE(list->property("count").toInt(), 2);
        QTRY_VERIFY(!itemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).isEmpty());
        QVERIFY(visibleItemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).isEmpty());

        QVERIFY(pinAndWait(fixture, OfflineController::Playlist, kPlaylist));
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).size(), 1);
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).constFirst()->property("itemState").toInt(),
                     int(OfflineController::Ready));
        saveImage(fixture.window, QStringLiteral("offline-playlist-icon"));
    }

    // Commit 6: the result of a search shows the badge of an album and the icon of a song.
    void searchResultsShowTheState()
    {
        UiFixture fixture(configFile("searchicon"));
        QVERIFY(prepare(fixture));
        QVERIFY(pinAndWait(fixture, OfflineController::Album, kAlbum));
        QVERIFY(pinAndWait(fixture, OfflineController::Song, kSong));
        // The search matches the names. The albums are named "Album ...", and the songs "Song ...".
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "search", Q_ARG(QString, QStringLiteral("Album"))));
        QTRY_VERIFY(fixture.search.state() == Search::Done);
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-search-albums"));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "search", Q_ARG(QString, QStringLiteral("Song"))));
        QTRY_VERIFY(fixture.search.state() == Search::Done);
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-search-songs"));
    }

    // Commit 6: in offline mode a queue row of a song that is not ready is dimmed.
    void queueRowIsDimmedInOfflineModeWhenTheSongIsNotReady()
    {
        UiFixture fixture(configFile("queuedim"));
        QVERIFY(prepare(fixture));
        QVERIFY(pinAndWait(fixture, OfflineController::Song, kSong));
        fixture.settings.setSidePanelModule(QStringLiteral("queue"));
        fixture.settings.setSidePanelVisible(true);

        const QString other = QStringLiteral("s1-0-1");
        Song ready;
        ready.id = kSong;
        ready.title = QStringLiteral("Ready song");
        ready.durationMs = 30'000;
        Song notReady;
        notReady.id = other;
        notReady.title = QStringLiteral("Other song");
        notReady.durationMs = 30'000;
        fixture.playback.controller()->playSongs({ready, notReady}, 0);
        fixture.playback.controller()->setVolume(0);
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);

        auto rowOpacity = [&fixture](int row) {
            return itemsNamed(fixture.window, QStringLiteral("queueTime")).at(row)->parentItem()->opacity();
        };
        // Online all rows are the same.
        QCOMPARE(rowOpacity(0), 1.0);
        QCOMPARE(rowOpacity(1), 1.0);

        QVERIFY(fixture.session.offlineMode()->setManualOffline(true));
        QTRY_VERIFY(fixture.session.offlineMode()->isOffline());
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);
        QCOMPARE(rowOpacity(0), 1.0);
        QCOMPARE(rowOpacity(1), 0.5);
        saveImage(fixture.window, QStringLiteral("offline-queue-dimmed"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiOffline test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uioffline.moc"
