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

#if ARAEPLAY_UI_RUST
struct Offline {
    using Kind = OfflineControllerEnums::Kind;
    using ItemState = OfflineControllerEnums::ItemState;
    static constexpr Kind Song = OfflineControllerEnums::Song;
    static constexpr Kind Album = OfflineControllerEnums::Album;
    static constexpr Kind Playlist = OfflineControllerEnums::Playlist;
    static constexpr ItemState Ready = OfflineControllerEnums::Ready;
    static constexpr int DiskFull = OfflineControllerEnums::DiskFull;
    static constexpr int NoProblem = OfflineControllerEnums::NoProblem;
};
constexpr int kSearchDone = int(SearchEnums::Done);
#else
struct Offline {
    using Kind = OfflineController::Kind;
    using ItemState = OfflineController::ItemState;
    static constexpr Kind Song = OfflineController::Song;
    static constexpr Kind Album = OfflineController::Album;
    static constexpr Kind Playlist = OfflineController::Playlist;
    static constexpr ItemState Ready = OfflineController::Ready;
    static constexpr int DiskFull = OfflineController::DiskFull;
    static constexpr int NoProblem = OfflineController::NoProblem;
};
constexpr int kSearchDone = int(Search::Done);
#endif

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
    // The first grab can show the frame that the window drew before the last changes.
    for (int i = 0; i < 3; ++i) {
        static_cast<void>(window->grabWindow());
        QTest::qWait(300);
    }
    const QImage image = window->grabWindow();
    QVERIFY2(!image.isNull(), qPrintable(name));
    QVERIFY(image.save(QDir(directory).filePath(name + QStringLiteral(".png"))));
}

/// The offline controller as QML sees it. The test reads the properties and calls the invokable methods, so the same test runs with
/// the C++ object and with the Rust object.
class OfflineView
{
public:
    explicit OfflineView(QObject *object)
        : m_object(object)
    {
    }

    QObject *object() const { return m_object; }
    bool storageChosen() const { return Testing::prop<bool>(m_object, "storageChosen"); }
    QString storageDirectory() const { return Testing::prop<QString>(m_object, "storageDirectory"); }
    bool hasPins() const { return Testing::prop<bool>(m_object, "hasPins"); }
    int waitingCount() const { return Testing::prop<int>(m_object, "waitingCount"); }
    bool isDownloading() const { return Testing::prop<bool>(m_object, "downloading"); }
    bool isPaused() const { return Testing::prop<bool>(m_object, "paused"); }
    int batchDone() const { return Testing::prop<int>(m_object, "batchDone"); }
    /// The value of the enum OfflineController::Problem.
    int problem() const { return Testing::prop<QVariant>(m_object, "problem").toInt(); }
    QString problemText() const { return Testing::prop<QString>(m_object, "problemText"); }
    QString usedText() const { return Testing::prop<QString>(m_object, "usedText"); }

    bool isPinned(Offline::Kind kind, const QString &id) const
    {
        return Testing::invokeR<bool>(m_object, "isPinned", Testing::EnumArg{offlineKindTypeName, kind}, id);
    }
    Offline::ItemState songState(const QString &id) const
    {
        return Testing::invokeEnum<Offline::ItemState>(m_object, "songState", id);
    }
    Offline::ItemState albumState(const QString &id) const
    {
        return Testing::invokeEnum<Offline::ItemState>(m_object, "albumState", id);
    }
    Offline::ItemState playlistState(const QString &id) const
    {
        return Testing::invokeEnum<Offline::ItemState>(m_object, "playlistState", id);
    }
    void setPinned(Offline::Kind kind, const QString &id, const QString &name, bool pinned)
    {
        Testing::invoke(m_object, "setPinned", Testing::EnumArg{offlineKindTypeName, kind}, id, name, pinned);
    }
    void confirmFolder(const QString &directory) { Testing::invoke(m_object, "confirmFolder", directory); }
    void changeFolder(const QString &directory) { Testing::invoke(m_object, "changeFolder", directory); }
    void resume() { Testing::invoke(m_object, "resume"); }

private:
    QObject *m_object;
};

/// A spy on the signal "name" of "object". The signal is found by its name, so the same test runs with the C++ and the Rust object.
QSignalSpy signalSpy(const QObject *object, const char *name)
{
    const QMetaObject *meta = object->metaObject();
    for (int i = 0; i < meta->methodCount(); ++i) {
        const QMetaMethod method = meta->method(i);
        if (method.methodType() == QMetaMethod::Signal && method.name() == name) {
            return QSignalSpy(object, method);
        }
    }
    return QSignalSpy(object, QMetaMethod());
}

/// The object of the offline mode. It is the property "offlineMode" of the session.
QObject *offlineModeOf(UiFixture &fixture)
{
    return Testing::child(fixture.sessionObject(), "offlineMode");
}

bool offlineFlag(UiFixture &fixture, const char *name)
{
    return Testing::prop<bool>(offlineModeOf(fixture), name);
}

/// The value of the enum OfflineMode::State.
int offlineModeState(UiFixture &fixture)
{
    return Testing::prop<QVariant>(offlineModeOf(fixture), "state").toInt();
}

bool setManualOffline(UiFixture &fixture, bool manual)
{
    return Testing::invokeR<bool>(offlineModeOf(fixture), "setManualOffline", manual);
}

void goOnline(UiFixture &fixture)
{
    Testing::invoke(offlineModeOf(fixture), "goOnline");
}

/// The number of changes that wait for the server. It is the property "pendingCount" of the write queue of the session.
int pendingWrites(UiFixture &fixture)
{
    return Testing::prop<int>(Testing::child(fixture.sessionObject(), "writeQueue"), "pendingCount");
}

/// The group of the playback object.
QObject *groupOf(UiFixture &fixture)
{
    return Testing::child(fixture.playbackObject(), "group");
}

/// The value of the enum Search::State.
int searchState(UiFixture &fixture)
{
    return Testing::prop<QVariant>(fixture.searchObject(), "state").toInt();
}

/// The id of the song of a row in the queue.
QString songIdAt(UiFixture &fixture, int row)
{
    return Testing::invokeR<QVariant>(fixture.queueObject(), "item", row).value<Song>().id;
}

/// Choose the folder and wait until all files of the pins are on the disk.
bool pinAndWait(UiFixture &fixture, Offline::Kind kind, const QString &id)
{
    OfflineView controller(fixture.offlineControllerObject());
    if (!controller.storageChosen()) {
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        if (!QTest::qWaitFor([&controller]() { return controller.storageChosen(); }, 5'000)) {
            return false;
        }
    }
    controller.setPinned(kind, id, id, true);
    return QTest::qWaitFor(
        [&controller, kind, id]() {
            return controller.isPinned(kind, id) && controller.hasPins() && controller.waitingCount() == 0
                && (kind == Offline::Song ? controller.songState(id) == Offline::Ready
                    : kind == Offline::Album ? controller.albumState(id) == Offline::Ready
                                                      : controller.playlistState(id) == Offline::Ready);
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
        fixture.setFreeSpaceBytes(kPlentyOfSpace);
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

    /// Make API requests fail until the mode switches to OfflineAutomatic. Each refresh reaches the stopped server, and a failed sync
    /// counts as a failure of the requests.
    static void failRequests(UiFixture &fixture)
    {
        for (int i = 0; i < 6 && offlineModeState(fixture) != OfflineMode::OfflineAutomatic; ++i) {
            Testing::invoke(fixture.sessionObject(), "refresh", true);
            QTest::qWait(250);
        }
        QTRY_COMPARE_WITH_TIMEOUT(offlineModeState(fixture), int(OfflineMode::OfflineAutomatic), 30'000);
    }

    static QQuickWindow *settingsWindow(UiFixture &fixture)
    {
        return fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
    }

    /// Open the settings category "Offline" and return the settings window.
    static QQuickWindow *openOfflineSettings(UiFixture &fixture)
    {
        if (!QMetaObject::invokeMethod(fixture.window, "openSettings", Q_ARG(QString, QStringLiteral("offline")))) {
            return nullptr;
        }
        QQuickWindow *settings = settingsWindow(fixture);
        return settings && QTest::qWaitFor([&fixture]() { return itemNamed(settingsWindow(fixture), QStringLiteral("workOfflineBox")) != nullptr; }, 10'000) ? settings : nullptr;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    // The values of Kirigami.MessageType.
    static constexpr int kInformation = 0;
    static constexpr int kWarning = 2;
    static constexpr int kError = 3;

    /// True when an item of the window shows the text. Kirigami shows a passive notification as a label in the overlay of the window.
    static bool textShown(UiFixture &fixture, const QString &text)
    {
        for (QQuickItem *item : itemsBelow(fixture.window->contentItem())) {
            if (item->isVisible() && item->property("text").toString() == text) {
                return true;
            }
        }
        return false;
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
        OfflineView controller(fixture.offlineControllerObject());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("albumGrid")) != nullptr);

        QObject *menu = nullptr;
        QObject *item = nullptr;
        QTRY_VERIFY((item = openAlbumMenu(fixture, kAlbum, &menu)) != nullptr);
        QVERIFY(item->property("enabled").toBool());
        QVERIFY(!item->property("checked").toBool());
        QCOMPARE(item->property("text").toString(), QStringLiteral("Available offline"));

        QSignalSpy needed = signalSpy(controller.object(), "folderChoiceNeeded");
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE(needed.count(), 1);
        QObject *dialog = folderDialog(fixture);
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("visible").toBool());
        // No pin exists before the user chooses the folder.
        QVERIFY(!controller.storageChosen());
        QVERIFY(!controller.hasPins());
        // The dialog sets the folder when it has opened.
        QTRY_VERIFY(!dialog->property("directory").toString().isEmpty());
        QCOMPARE(dialog->property("directory").toString(), controller.storageDirectory());

        QObject *confirm = footerAction(dialog, QStringLiteral("offlineFolderConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(confirm->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(controller.storageChosen());
        QTRY_VERIFY(controller.isPinned(Offline::Album, kAlbum));
        QTRY_VERIFY(controller.hasPins());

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
        OfflineView controller(fixture.offlineControllerObject());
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

        QVERIFY(!controller.storageChosen());
        QVERIFY(!controller.isPinned(Offline::Album, kOtherAlbum));
        QVERIFY(!controller.hasPins());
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
        OfflineView controller(fixture.offlineControllerObject());
        // The folder is chosen, so a pin starts at once.
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(controller.storageChosen());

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
        QTRY_VERIFY(controller.isPinned(Offline::Song, kSong));
        QTRY_VERIFY(songItem->property("checked").toBool());
        // A second click removes the pin, and the check mark goes away.
        QVERIFY(QMetaObject::invokeMethod(songItem, "triggered"));
        QTRY_VERIFY(!controller.isPinned(Offline::Song, kSong));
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
        controller.setPinned(Offline::Playlist, kPlaylist, QStringLiteral("Favourites mix"), true);
        QTRY_VERIFY(playlistItem->property("checked").toBool());
        closeMenu(playlistMenu);
    }

    // Case 4: the page action of an album page.
    void pageActionIsCheckedForAPinnedAlbumAndAClickRemovesThePin()
    {
        UiFixture fixture(configFile("action"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(controller.storageChosen());
        controller.setPinned(Offline::Album, kAlbum, kAlbum, true);
        QTRY_VERIFY(controller.hasPins());

        const QVariantMap properties{{QStringLiteral("albumId"), kAlbum}, {QStringLiteral("title"), kAlbum}};
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties)));
        QObject *page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *action = page->findChild<QObject *>(QStringLiteral("offlineAction"));
        QVERIFY(action);
        QVERIFY(action->property("visible").toBool());
        QTRY_VERIFY(action->property("checked").toBool());

        QVERIFY(QMetaObject::invokeMethod(action, "trigger"));
        QTRY_VERIFY(!controller.isPinned(Offline::Album, kAlbum));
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
        OfflineView controller(fixture.offlineControllerObject());
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(controller.storageChosen());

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
        QSignalSpy messages = signalSpy(controller.object(), "message");
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE(messages.count(), 1);
        QVERIFY(messages.constFirst().constFirst().toString().contains(QStringLiteral("Lost song")));
        QTRY_VERIFY(!controller.isPinned(Offline::Song, kSong));
        QTRY_VERIFY(!item->property("checked").toBool());
        QVERIFY(!controller.hasPins());
        closeMenu(songMenu);
    }

    // Commit 6: the badge on the album tile follows the pin.
    void albumTileShowsABadgeForAPinnedAlbum()
    {
        UiFixture fixture(configFile("badge"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("albumGrid")) != nullptr);
        QTRY_VERIFY(!itemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());
        // No pin: no badge.
        QVERIFY(visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());

        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).size(), 1);
        QQuickItem *badge = visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).constFirst();
        QTRY_COMPARE(badge->property("itemState").toInt(), int(Offline::Ready));
        QCOMPARE(badge->property("source").toString(), QStringLiteral("state-ok"));
        QVERIFY(!badge->property("stateText").toString().isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-album-badge"));

        controller.setPinned(Offline::Album, kAlbum, kAlbum, false);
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

        QVERIFY(pinAndWait(fixture, Offline::Song, kFirstSong));
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty());
        // Only the pinned song shows an icon. The other rows keep the empty column.
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).size(), 1);
        QQuickItem *icon = visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).constFirst();
        QCOMPARE(icon->property("songId").toString(), kFirstSong);
        QTRY_COMPARE(icon->property("itemState").toInt(), int(Offline::Ready));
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

        QVERIFY(pinAndWait(fixture, Offline::Playlist, kPlaylist));
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).size(), 1);
        QTRY_COMPARE(visibleItemsNamed(fixture.window, QStringLiteral("playlistOfflineIcon")).constFirst()->property("itemState").toInt(),
                     int(Offline::Ready));
        saveImage(fixture.window, QStringLiteral("offline-playlist-icon"));
    }

    // Commit 6: the result of a search shows the badge of an album and the icon of a song.
    void searchResultsShowTheState()
    {
        UiFixture fixture(configFile("searchicon"));
        QVERIFY(prepare(fixture));
        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));
        // The search matches the names. The albums are named "Album ...", and the songs "Song ...".
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "search", Q_ARG(QString, QStringLiteral("Album"))));
        QTRY_VERIFY(searchState(fixture) == kSearchDone);
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("albumOfflineIcon")).isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-search-albums"));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "search", Q_ARG(QString, QStringLiteral("Song"))));
        QTRY_VERIFY(searchState(fixture) == kSearchDone);
        QTRY_VERIFY(!visibleItemsNamed(fixture.window, QStringLiteral("songOfflineIcon")).isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-search-songs"));
    }

    // Case 1: the button of the top bar is hidden with no pin, and it shows after a pin.
    void theButtonShowsOnlyWhenAPinExists()
    {
        UiFixture fixture(configFile("button"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QVERIFY(!button->isVisible());

        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));
        QTRY_VERIFY(button->isVisible());
        // All is ready: no bar, no mark.
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineButtonProgress"));
        QQuickItem *mark = itemNamed(fixture.window, QStringLiteral("offlineButtonError"));
        QVERIFY(bar && mark);
        QVERIFY(!bar->isVisible());
        QVERIFY(!mark->isVisible());
        saveImage(fixture.window, QStringLiteral("offline-button"));

        controller.setPinned(Offline::Album, kAlbum, kAlbum, false);
        QTRY_VERIFY(!button->isVisible());
    }

    // Case 6: the popup opens from the button, lists the pins, shows the progress label during a slow download, and pauses.
    void thePopupListsThePinsAndPausesTheDownload()
    {
        UiFixture fixture(configFile("popup"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(controller.storageChosen());

        fixture.server.latencyMs = 1'000;
        controller.setPinned(Offline::Album, kAlbum, kAlbum, true);
        QTRY_VERIFY_WITH_TIMEOUT(controller.isDownloading(), 30'000);
        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QTRY_VERIFY(button->isVisible());
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);

        // The content exists only while the popup is open.
        QVERIFY(!popup->property("visible").toBool());
        QVERIFY(itemsNamed(fixture.window, QStringLiteral("offlinePinList")).isEmpty());
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QTRY_VERIFY(popup->property("visible").toBool());
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinList")).size(), 1);
        QQuickItem *list = itemsNamed(fixture.window, QStringLiteral("offlinePinList")).constFirst();
        QTRY_COMPARE(list->property("count").toInt(), 1);
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 1);
        QCOMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).constFirst()->property("itemId").toString(), kAlbum);

        // The popup stays inside the window.
        QQuickItem *popupItem = qobject_cast<QQuickItem *>(popup->property("contentItem").value<QObject *>());
        QVERIFY(popupItem);
        const QRectF area = popupItem->mapRectToScene(popupItem->boundingRect());
        QVERIFY(area.left() >= 0);
        QVERIFY(area.right() <= fixture.window->width());
        QVERIFY(area.bottom() <= fixture.window->height());

        QQuickItem *run = nullptr;
        QTRY_VERIFY((run = itemNamed(fixture.window, QStringLiteral("offlineRunLabel"))) != nullptr);
        QTRY_VERIFY(run->isVisible());
        QTRY_VERIFY(run->property("text").toString().startsWith(QStringLiteral("Downloading ")));
        QQuickItem *runBar = itemNamed(fixture.window, QStringLiteral("offlineRunProgress"));
        QVERIFY(runBar && runBar->isVisible());
        QQuickItem *buttonBar = itemNamed(fixture.window, QStringLiteral("offlineButtonProgress"));
        QVERIFY(buttonBar && buttonBar->isVisible());
        // The image shows the bars with a part of the work done.
        QTRY_VERIFY_WITH_TIMEOUT(controller.batchDone() >= 2, 30'000);
        QVERIFY(controller.isDownloading());
        saveImage(fixture.window, QStringLiteral("offline-popup-downloading"));

        // The pause button pauses and resumes.
        QQuickItem *pause = itemNamed(fixture.window, QStringLiteral("offlinePauseButton"));
        QVERIFY(pause && pause->isVisible());
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY(controller.isPaused());
        QTRY_VERIFY(run->property("text").toString().startsWith(QStringLiteral("Paused: ")));
        QVERIFY(!runBar->isVisible());
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY(!controller.isPaused());
        QTRY_VERIFY(run->property("text").toString().startsWith(QStringLiteral("Downloading ")));

        // A click on the button closes the popup, and the content goes away.
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QTRY_VERIFY(!popup->property("visible").toBool());
        QTRY_VERIFY(itemsNamed(fixture.window, QStringLiteral("offlinePinList")).isEmpty());

        fixture.server.latencyMs = 0;
        QTRY_VERIFY_WITH_TIMEOUT(controller.waitingCount() == 0, 60'000);
    }

    // Case 6: the footer shows the space, and the button of the settings opens the settings window and closes the popup.
    void theSettingsButtonOpensTheSettingsAndClosesThePopup()
    {
        UiFixture fixture(configFile("popupsettings"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));
        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QTRY_VERIFY(popup->property("visible").toBool());
        QQuickItem *space = nullptr;
        QTRY_VERIFY((space = itemNamed(fixture.window, QStringLiteral("offlineSpaceLabel"))) != nullptr);
        QVERIFY(!space->property("text").toString().isEmpty());
        QCOMPARE(space->property("text").toString().contains(controller.usedText()), true);

        // The button opens the settings category "Offline".
        QQuickItem *settingsButton = itemNamed(fixture.window, QStringLiteral("offlineSettingsButton"));
        QVERIFY(settingsButton);
        QVERIFY(QMetaObject::invokeMethod(settingsButton, "clicked"));
        QTRY_VERIFY(!popup->property("visible").toBool());
        QObject *settingsWindow = fixture.window->findChild<QObject *>(QStringLiteral("settingsWindow"));
        QVERIFY(settingsWindow);
        QTRY_VERIFY(settingsWindow->property("visible").toBool());
        QCOMPARE(settingsWindow->property("currentCategory").toString(), QStringLiteral("offline"));
    }

    // The popup shows a problem that stops all downloads.
    void thePopupShowsAProblemOfTheDownloads()
    {
        UiFixture fixture(configFile("problem"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        // The disk has no room.
        fixture.setFreeSpaceBytes(0);
        controller.confirmFolder(fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(controller.storageChosen());
        controller.setPinned(Offline::Album, kAlbum, kAlbum, true);
        QTRY_COMPARE_WITH_TIMEOUT(controller.problem(), int(Offline::DiskFull), 30'000);

        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QQuickItem *mark = itemNamed(fixture.window, QStringLiteral("offlineButtonError"));
        QVERIFY(mark);
        QTRY_VERIFY(mark->isVisible());
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QQuickItem *message = nullptr;
        QTRY_VERIFY((message = itemNamed(fixture.window, QStringLiteral("offlineProblemMessage"))) != nullptr);
        QTRY_VERIFY(message->isVisible());
        QCOMPARE(message->property("text").toString(), controller.problemText());
        QVERIFY(!message->property("text").toString().isEmpty());
        saveImage(fixture.window, QStringLiteral("offline-popup-problem"));

        // "Try again" asks the downloader to go on. With room on the disk the problem goes away.
        fixture.setFreeSpaceBytes(kPlentyOfSpace);
        controller.resume();
        QTRY_COMPARE_WITH_TIMEOUT(controller.problem(), int(Offline::NoProblem), 30'000);
        QTRY_VERIFY(!message->isVisible());
        QTRY_VERIFY_WITH_TIMEOUT(controller.waitingCount() == 0, 30'000);
    }

    /// Open the popup and return the row of a pin.
    static QQuickItem *rowOf(UiFixture &fixture, const QString &itemId)
    {
        for (QQuickItem *row : itemsNamed(fixture.window, QStringLiteral("offlinePinRow"))) {
            if (row->property("itemId").toString() == itemId) {
                return row;
            }
        }
        return nullptr;
    }

    static QQuickItem *removeButtonOf(QQuickItem *row)
    {
        for (QQuickItem *item : itemsBelow(row)) {
            if (item->objectName() == QStringLiteral("offlinePinRemoveButton")) {
                return item;
            }
        }
        return nullptr;
    }

    // Case 7: the remove button of an album asks first. The remove button of a song removes at once.
    void removeAsksForAnAlbumAndNotForASong()
    {
        UiFixture fixture(configFile("remove"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));

        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 2);
        QObject *dialog = popup->findChild<QObject *>(QStringLiteral("offlineRemoveDialog"));
        QVERIFY(dialog);
        QVERIFY(!dialog->property("visible").toBool());

        // The album: the dialog opens, and Cancel keeps the pin.
        QQuickItem *albumRow = rowOf(fixture, kAlbum);
        QVERIFY(albumRow);
        QQuickItem *albumRemove = removeButtonOf(albumRow);
        QVERIFY(albumRemove);
        QVERIFY(QMetaObject::invokeMethod(albumRemove, "clicked"));
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(controller.isPinned(Offline::Album, kAlbum));
        QVERIFY(!albumRow->property("name").toString().isEmpty());
        QVERIFY(dialog->property("subtitle").toString().contains(albumRow->property("name").toString()));
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY(controller.isPinned(Offline::Album, kAlbum));
        QCOMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 2);

        // The song: no dialog, the pin goes at once.
        QQuickItem *songRow = rowOf(fixture, kSong);
        QVERIFY(songRow);
        QQuickItem *songRemove = removeButtonOf(songRow);
        QVERIFY(songRemove);
        QVERIFY(QMetaObject::invokeMethod(songRemove, "clicked"));
        QVERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(!controller.isPinned(Offline::Song, kSong));
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 1);

        // The album again, and now the user confirms.
        albumRow = rowOf(fixture, kAlbum);
        QVERIFY(albumRow);
        QVERIFY(QMetaObject::invokeMethod(removeButtonOf(albumRow), "clicked"));
        QTRY_VERIFY(dialog->property("visible").toBool());
        QObject *confirm = dialog->findChild<QObject *>(QStringLiteral("offlineRemoveConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(!controller.isPinned(Offline::Album, kAlbum));
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 0);
        QTRY_VERIFY(!controller.hasPins());
    }

    // Case 8: a click on an album row opens the album page and closes the popup. A click on a song row does nothing.
    void aClickOnARowOpensThePageAndClosesThePopup()
    {
        UiFixture fixture(configFile("rowclick"));
        QVERIFY(prepare(fixture));
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));
        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));

        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("offlineButton"));
        QVERIFY(button);
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("offlinePinRow")).size(), 2);
        QTRY_VERIFY(popup->property("visible").toBool());

        QObject *stack = fixture.window->property("pageStack").value<QObject *>();
        QVERIFY(stack);
        const int depth = stack->property("depth").toInt();

        QQuickItem *songRow = rowOf(fixture, kSong);
        QVERIFY(songRow);
        QVERIFY(!songRow->property("hoverEnabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(songRow, "clicked"));
        QCOMPARE(stack->property("depth").toInt(), depth);
        QVERIFY(popup->property("visible").toBool());

        QQuickItem *albumRow = rowOf(fixture, kAlbum);
        QVERIFY(albumRow);
        QVERIFY(QMetaObject::invokeMethod(albumRow, "clicked"));
        QTRY_COMPARE(stack->property("depth").toInt(), depth + 1);
        QObject *page = stack->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QCOMPARE(page->property("albumId").toString(), kAlbum);
        QTRY_VERIFY(!popup->property("visible").toBool());
    }

    // Commit 6: in offline mode a queue row of a song that is not ready is dimmed.
    void queueRowIsDimmedInOfflineModeWhenTheSongIsNotReady()
    {
        UiFixture fixture(configFile("queuedim"));
        QVERIFY(prepare(fixture));
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));
        Testing::setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        Testing::setProp(fixture.settingsObject(), "sidePanelVisible", true);

        const QString other = QStringLiteral("s1-0-1");
        Song ready;
        ready.id = kSong;
        ready.title = QStringLiteral("Ready song");
        ready.durationMs = 30'000;
        Song notReady;
        notReady.id = other;
        notReady.title = QStringLiteral("Other song");
        notReady.durationMs = 30'000;
        Testing::invoke(fixture.playbackObject(), "playSongList", QVariantList{QVariant::fromValue(ready), QVariant::fromValue(notReady)}, 0);
        Testing::setProp(fixture.controllerObject(), "volume", 0);
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);

        auto rowOpacity = [&fixture](int row) {
            return itemsNamed(fixture.window, QStringLiteral("queueTime")).at(row)->parentItem()->opacity();
        };
        // Online all rows are the same.
        QCOMPARE(rowOpacity(0), 1.0);
        QCOMPARE(rowOpacity(1), 1.0);

        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(offlineFlag(fixture, "offline"));
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);
        QCOMPARE(rowOpacity(0), 1.0);
        QCOMPARE(rowOpacity(1), 0.5);
        saveImage(fixture.window, QStringLiteral("offline-queue-dimmed"));
    }

    // Case 9: the offline bar. Hidden online. Manual offline shows it as information, and "Go online" hides it.
    void theBarShowsTheManualOfflineModeAndGoOnlineHidesIt()
    {
        UiFixture fixture(configFile("barmanual"));
        QVERIFY(prepare(fixture));
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(!bar->isVisible());

        // The check box "Work offline" of the settings page switches the mode.
        QQuickWindow *settings = openOfflineSettings(fixture);
        QVERIFY(settings);
        QQuickItem *box = itemNamed(settings, QStringLiteral("workOfflineBox"));
        QVERIFY(box);
        QVERIFY(box->isEnabled());
        QVERIFY(!box->property("checked").toBool());
        click(settings, box);
        QVERIFY(offlineFlag(fixture, "manualOffline"));
        QTRY_VERIFY(bar->isVisible());
        QVERIFY(box->property("checked").toBool());
        QCOMPARE(bar->property("type").toInt(), kInformation);
        QCOMPARE(bar->property("text").toString(), QStringLiteral("Offline mode is on."));
        QObject *action = bar->findChild<QObject *>(QStringLiteral("goOnlineAction"));
        QVERIFY(action);
        QCOMPARE(action->property("text").toString(), QStringLiteral("Go online"));
        // The bar lies in the header, below the tool bar, over the full width of the window.
        QCOMPARE(bar->mapToScene(QPointF(0, 0)).x(), 0.0);
        QTRY_COMPARE(bar->width(), double(fixture.window->width()));
        saveImage(fixture.window, QStringLiteral("offline-bar-manual"));

        QVERIFY(QMetaObject::invokeMethod(action, "trigger"));
        QTRY_VERIFY(!offlineFlag(fixture, "offline"));
        QTRY_VERIFY(!bar->isVisible());
        QTRY_VERIFY(!box->property("checked").toBool());

        // The box switches the manual choice off again.
        click(settings, box);
        QTRY_VERIFY(offlineFlag(fixture, "manualOffline"));
        click(settings, box);
        QTRY_VERIFY(!offlineFlag(fixture, "manualOffline"));
        QTRY_VERIFY(!bar->isVisible());
    }

    // Case 9: three failed requests show the bar as a warning. The next probe after the server is back hides it.
    void theBarShowsTheAutomaticOfflineModeUntilTheServerIsBack()
    {
        UiFixture fixture(configFile("barauto"));
        QVERIFY(prepare(fixture));
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(!bar->isVisible());

        fixture.setOfflineProbeIntervalMs(250);
        fixture.server.http().stop();
        failRequests(fixture);
        QTRY_VERIFY(bar->isVisible());
        QCOMPARE(bar->property("type").toInt(), kWarning);
        QVERIFY(bar->property("text").toString().startsWith(QStringLiteral("The server cannot be reached. The application is offline.")));
        saveImage(fixture.window, QStringLiteral("offline-bar-automatic"));

        QVERIFY(fixture.server.http().start());
        QTRY_VERIFY_WITH_TIMEOUT(!offlineFlag(fixture, "offline"), 30'000);
        QTRY_VERIFY(!bar->isVisible());
    }

    // Case 9: a "Go online" that finds no server gives a passive notification (the signal of the mode).
    void goOnlineWithoutAServerKeepsTheBarAndSendsTheFailure()
    {
        UiFixture fixture(configFile("barfail"));
        QVERIFY(prepare(fixture));
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(bar->isVisible());
        fixture.server.http().stop();
        fixture.setOfflineProbeIntervalMs(60'000);
        QSignalSpy failed = signalSpy(offlineModeOf(fixture), "goOnlineFailed");
        QObject *action = bar->findChild<QObject *>(QStringLiteral("goOnlineAction"));
        QVERIFY(action);
        QVERIFY(QMetaObject::invokeMethod(action, "trigger"));
        QTRY_COMPARE_WITH_TIMEOUT(failed.count(), 1, 30'000);
        // The manual choice ended. The state is automatic until the server answers.
        QVERIFY(bar->isVisible());
        QTRY_COMPARE(bar->property("type").toInt(), kWarning);
        QTRY_VERIFY(action->property("enabled").toBool());
    }

    // Case 10: the bar shows the number of changes that wait for the server.
    void theBarShowsTheNumberOfWaitingChanges()
    {
        UiFixture fixture(configFile("barwrites"));
        QVERIFY(prepare(fixture));
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(bar->isVisible());
        QCOMPARE(bar->property("text").toString(), QStringLiteral("Offline mode is on."));

        Song song;
        song.id = kFirstSong;
        song.title = QStringLiteral("First");
        Testing::invoke(fixture.annotationsObject(), "setStarred", QVariant::fromValue(song), true);
        QTRY_COMPARE_WITH_TIMEOUT(pendingWrites(fixture), 1, 15'000);
        QTRY_COMPARE(bar->property("text").toString(), QStringLiteral("Offline mode is on. 1 change waits for the server."));

        song.id = kSong;
        Testing::invoke(fixture.annotationsObject(), "setStarred", QVariant::fromValue(song), true);
        QTRY_COMPARE_WITH_TIMEOUT(pendingWrites(fixture), 2, 15'000);
        QTRY_COMPARE(bar->property("text").toString(), QStringLiteral("Offline mode is on. 2 changes wait for the server."));
    }

    // Point 12 of the design: at the minimum width of the window the text of the bar wraps. It does not clip.
    void theBarWrapsItsTextInANarrowWindow()
    {
        UiFixture fixture(configFile("barnarrow"));
        QVERIFY(prepare(fixture));
        QQuickItem *bar = itemNamed(fixture.window, QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(bar->isVisible());
        Song song;
        song.id = kFirstSong;
        song.title = QStringLiteral("First");
        Testing::invoke(fixture.annotationsObject(), "setStarred", QVariant::fromValue(song), true);
        QTRY_COMPARE_WITH_TIMEOUT(pendingWrites(fixture), 1, 15'000);
        QTRY_VERIFY(bar->property("text").toString().contains(QStringLiteral("waits")));
        QTRY_VERIFY(bar->height() > 0);
        const qreal wideHeight = bar->height();

        fixture.window->resize(fixture.window->minimumWidth(), fixture.window->height());
        QTRY_COMPARE(int(fixture.window->width()), fixture.window->minimumWidth());
        QTRY_VERIFY(bar->height() > wideHeight);
        // The bar and the action stay inside the window.
        QTRY_COMPARE(bar->width(), double(fixture.window->width()));
        QQuickItem *button = nullptr;
        for (QQuickItem *item : itemsBelow(bar)) {
            if (item->objectName().isEmpty() && item->isVisible() && item->property("text").toString() == QStringLiteral("Go online")) {
                button = item;
            }
        }
        QVERIFY(button);
        const QRectF area = button->mapRectToScene(button->boundingRect());
        QVERIFY(area.left() >= 0);
        QVERIFY(area.right() <= fixture.window->width());
        saveImage(fixture.window, QStringLiteral("offline-bar-narrow"));
    }

    // Case 11: in offline mode the album grid and the album page show the ready songs only, and "Play" queues the same songs.
    void offlinePagesShowOnlyWhatIsReady()
    {
        UiFixture fixture(configFile("pages"));
        QVERIFY(prepare(fixture));
        // Two songs of the album are ready. The album has five songs.
        QVERIFY(pinAndWait(fixture, Offline::Song, QStringLiteral("s0-0-1")));
        QVERIFY(pinAndWait(fixture, Offline::Song, QStringLiteral("s0-0-3")));

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QQuickItem *grid = nullptr;
        QTRY_VERIFY((grid = itemNamed(fixture.window, QStringLiteral("albumGrid"))) != nullptr);
        QTRY_COMPARE(grid->property("count").toInt(), 18);

        QVERIFY(setManualOffline(fixture, true));
        QTRY_COMPARE(grid->property("count").toInt(), 1);

        const QVariantMap properties{{QStringLiteral("albumId"), kAlbum}, {QStringLiteral("title"), kAlbum}};
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties)));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("songList"))) != nullptr);
        QTRY_COMPARE(list->property("count").toInt(), 2);

        Testing::invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), kAlbum}});
        QTRY_COMPARE(Testing::prop<int>(fixture.queueObject(), "count"), 2);
        QCOMPARE(songIdAt(fixture, 0), QStringLiteral("s0-0-1"));
        QCOMPARE(songIdAt(fixture, 1), QStringLiteral("s0-0-3"));

        // Online again: the page shows the five songs.
        goOnline(fixture);
        QTRY_VERIFY(!offlineFlag(fixture, "offline"));
        QTRY_COMPARE(list->property("count").toInt(), 5);
    }

    // Case 12: the controls that need the server are off in offline mode. The heart works.
    void controlsThatNeedTheServerAreOff()
    {
        UiFixture fixture(configFile("controls"));
        QVERIFY(prepare(fixture));

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPlaylistsPage", Q_ARG(bool, false)));
        QQuickItem *playlists = nullptr;
        QTRY_VERIFY((playlists = itemNamed(fixture.window, QStringLiteral("myPlaylistList"))) != nullptr);
        QObject *page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *newPlaylist = page->findChild<QObject *>(QStringLiteral("newPlaylistAction"));
        QObject *importPlaylist = page->findChild<QObject *>(QStringLiteral("importPlaylistAction"));
        QObject *refresh = page->findChild<QObject *>(QStringLiteral("refreshAction"));
        QVERIFY(newPlaylist && importPlaylist && refresh);
        QObject *playlistMenu = playlists->findChild<QObject *>(QStringLiteral("playlistMenu"));
        QVERIFY(playlistMenu);
        QObject *addMenu = playlistMenu->findChild<QObject *>(QStringLiteral("addToPlaylistMenu"));
        QObject *rename = menuItemNamed(fixture.engine, playlistMenu, QStringLiteral("renamePlaylistItem"));
        QObject *remove = menuItemNamed(fixture.engine, playlistMenu, QStringLiteral("deletePlaylistItem"));
        QVERIFY(addMenu && rename && remove);
        for (QObject *control : {newPlaylist, importPlaylist, refresh, addMenu, rename, remove}) {
            QVERIFY2(control->property("enabled").toBool(), qPrintable(control->objectName()));
        }

        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(!newPlaylist->property("enabled").toBool());
        for (QObject *control : {newPlaylist, importPlaylist, refresh, addMenu, rename, remove}) {
            QVERIFY2(!control->property("enabled").toBool(), qPrintable(control->objectName()));
        }
        QCOMPARE(newPlaylist->property("tooltip").toString(), QStringLiteral("Not available in offline mode"));

        // The group page: the buttons are off, and the page tells why.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("GroupPage"))));
        QQuickItem *host = nullptr;
        QTRY_VERIFY((host = itemNamed(fixture.window, QStringLiteral("hostGroupButton"))) != nullptr);
        QQuickItem *join = itemNamed(fixture.window, QStringLiteral("joinGroupButton"));
        QQuickItem *label = itemNamed(fixture.window, QStringLiteral("groupUnavailableLabel"));
        QVERIFY(join && label);
        QVERIFY(!host->isEnabled());
        QVERIFY(!join->isEnabled());
        QVERIFY(label->isVisible());
        QCOMPARE(label->property("text").toString(), QStringLiteral("Not available in offline mode"));
        // The sidebar entry is off with a tooltip.
        QObject *groupAction = fixture.window->findChild<QObject *>(QStringLiteral("groupAction"));
        QVERIFY(groupAction);
        QVERIFY(!groupAction->property("enabled").toBool());
        QCOMPARE(groupAction->property("tooltip").toString(), QStringLiteral("Not available in offline mode"));

        // The heart goes into the queue of writes.
        Song song;
        song.id = kFirstSong;
        song.title = QStringLiteral("First");
        Testing::invoke(fixture.annotationsObject(), "setStarred", QVariant::fromValue(song), true);
        QTRY_COMPARE_WITH_TIMEOUT(pendingWrites(fixture), 1, 15'000);

        // Online again: all is on.
        goOnline(fixture);
        QTRY_VERIFY(!offlineFlag(fixture, "offline"));
        QTRY_VERIFY(host->isEnabled());
        QTRY_VERIFY(groupAction->property("enabled").toBool());
        QVERIFY(!label->isVisible());
        // The page of the playlists is new: its actions are on.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPlaylistsPage", Q_ARG(bool, false)));
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("myPlaylistList")) != nullptr);
        page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QVERIFY(page->findChild<QObject *>(QStringLiteral("newPlaylistAction"))->property("enabled").toBool());
        // The sync after the return online can run for a moment.
        QObject *refreshAgain = page->findChild<QObject *>(QStringLiteral("refreshAction"));
        QVERIFY(refreshAgain);
        QTRY_VERIFY_WITH_TIMEOUT(refreshAgain->property("enabled").toBool(), 30'000);
    }

    // Case 12: the playlist keys and the items that change a playlist are off in offline mode.
    void aPlaylistCannotBeChangedOffline()
    {
        UiFixture fixture(configFile("playlistedit"));
        QVERIFY(prepare(fixture));
        const QVariantMap properties{{QStringLiteral("playlistId"), kPlaylist}, {QStringLiteral("title"), kPlaylist}};
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, properties)));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window, QStringLiteral("songList"))) != nullptr);
        QTRY_VERIFY(list->property("editablePlaylist").toBool());
        QObject *page = fixture.window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QObject *rename = page->findChild<QObject *>(QStringLiteral("renamePlaylistAction"));
        QVERIFY(rename);
        QTRY_VERIFY(rename->property("enabled").toBool());

        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(!list->property("editablePlaylist").toBool());
        QTRY_VERIFY(!rename->property("enabled").toBool());
    }

    // Case 13: the placeholder of an empty list tells that nothing is available offline.
    void theOfflinePlaceholderShowsInAnEmptyList()
    {
        UiFixture fixture(configFile("placeholder"));
        QVERIFY(prepare(fixture));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QQuickItem *grid = nullptr;
        QTRY_VERIFY((grid = itemNamed(fixture.window, QStringLiteral("albumGrid"))) != nullptr);
        QTRY_COMPARE(grid->property("count").toInt(), 18);

        // Nothing is ready: the list is empty in offline mode.
        QVERIFY(setManualOffline(fixture, true));
        QTRY_COMPARE(grid->property("count").toInt(), 0);
        auto placeholderText = [&fixture]() {
            for (QQuickItem *item : itemsBelow(fixture.window->contentItem())) {
                if (item->isVisible() && item->property("text").toString().contains(QStringLiteral("available offline"))) {
                    return item->property("text").toString();
                }
            }
            return QString();
        };
        QTRY_COMPARE(placeholderText(), QStringLiteral("No albums are available offline"));

        for (const auto &[page, text] : {std::pair{"ArtistsPage", "No artists are available offline"},
                                          std::pair{"SongsPage", "No songs are available offline"},
                                          std::pair{"GenresPage", "No genres are available offline"}}) {
            QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QString::fromLatin1(page))));
            QTRY_COMPARE(placeholderText(), QString::fromLatin1(text));
        }
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPlaylistsPage", Q_ARG(bool, false)));
        QTRY_COMPARE(placeholderText(), QStringLiteral("No playlists are available offline"));
        saveImage(fixture.window, QStringLiteral("offline-placeholder"));

        // Online the plain texts come back.
        goOnline(fixture);
        QTRY_VERIFY(!offlineFlag(fixture, "offline"));
        QTRY_VERIFY(placeholderText().isEmpty());
    }

    // Case 14: the notice of the player is a passive notification.
    void theNoticeOfThePlayerIsAPassiveNotification()
    {
        UiFixture fixture(configFile("notice"));
        QVERIFY(prepare(fixture));
        const QString text = QStringLiteral("Two songs cannot play offline.");
        QVERIFY(!textShown(fixture, text));
        QVERIFY(QMetaObject::invokeMethod(fixture.playbackObject(), "offlineNotice", Q_ARG(QString, text)));
        QTRY_VERIFY(textShown(fixture, text));
    }

    // Case 15: "Download all again…" asks first. Cancel does nothing. "Download" starts the new downloads.
    void downloadAllAgainAsksFirst()
    {
        UiFixture fixture(configFile("redownload"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QQuickWindow *settings = nullptr;
        QQuickItem *button = nullptr;

        // Without a pin the button is off.
        QVERIFY((settings = openOfflineSettings(fixture)) != nullptr);
        QTRY_VERIFY((button = itemNamed(settings, QStringLiteral("redownloadButton"))) != nullptr);
        QVERIFY(!button->isEnabled());
        QVERIFY(pinAndWait(fixture, Offline::Album, kAlbum));
        QTRY_VERIFY(button->isEnabled());

        QObject *page = settings->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *dialog = page->findChild<QObject *>(QStringLiteral("redownloadDialog"));
        QObject *confirm = page->findChild<QObject *>(QStringLiteral("redownloadConfirmAction"));
        QVERIFY(dialog && confirm);
        QVERIFY(!dialog->property("visible").toBool());
        QSignalSpy messages = signalSpy(controller.object(), "message");

        // The click asks. Cancel leaves all as it is.
        click(settings, button);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(messages.isEmpty());
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QVERIFY(messages.isEmpty());

        // The files have the quality of the setting: nothing is queued.
        click(settings, button);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 1, 15'000);
        QCOMPARE(messages.constFirst().constFirst().toString(), QStringLiteral("All songs have this quality already."));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        // A new quality: the confirmation queues the five songs of the album.
        QQuickItem *format = itemNamed(settings, QStringLiteral("offlineFormatBox"));
        QVERIFY(format);
        QVERIFY(QMetaObject::invokeMethod(format, "activated", Q_ARG(int, 1)));
        click(settings, button);
        QTRY_VERIFY(dialog->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.count(), 2, 15'000);
        QCOMPARE(messages.at(1).constFirst().toString(), QStringLiteral("5 songs are queued for a new download."));
        saveImage(settings, QStringLiteral("offline-settings-quality"));
        QTRY_COMPARE_WITH_TIMEOUT(controller.waitingCount(), 0, 60'000);

        // The button is off in offline mode, with a tooltip.
        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(!button->isEnabled());
    }

    // Case 16: a new folder moves the files, and the label shows it. A nested folder gives an error in the page.
    void changeFolderMovesTheFilesAndTheLabelFollows()
    {
        UiFixture fixture(configFile("changefolder"));
        QVERIFY(prepare(fixture));
        OfflineView controller(fixture.offlineControllerObject());
        QVERIFY(pinAndWait(fixture, Offline::Song, kSong));
        QQuickWindow *settings = openOfflineSettings(fixture);
        QVERIFY(settings);
        QQuickItem *label = itemNamed(settings, QStringLiteral("settingsFolderLabel"));
        QQuickItem *used = itemNamed(settings, QStringLiteral("settingsUsedLabel"));
        QQuickItem *message = itemNamed(settings, QStringLiteral("settingsMoveMessage"));
        QQuickItem *change = itemNamed(settings, QStringLiteral("settingsFolderChangeButton"));
        QVERIFY(label && used && message && change);
        const QString oldFolder = fixture.data.filePath(QStringLiteral("offline-files"));
        QCOMPARE(label->property("text").toString(), oldFolder);
        QVERIFY(change->isEnabled());
        QVERIFY(!message->isVisible());
        QTRY_COMPARE(used->property("text").toString().right(8), QStringLiteral("(1 song)"));
        saveImage(settings, QStringLiteral("offline-settings"));

        // A nested folder is refused, and the page tells why.
        QSignalSpy finished = signalSpy(controller.object(), "moveFinished");
        controller.changeFolder(oldFolder + QStringLiteral("/inside"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 15'000);
        QVERIFY(!finished.constFirst().at(0).toBool());
        QTRY_VERIFY(message->isVisible());
        QCOMPARE(message->property("text").toString(), QStringLiteral("One folder is inside the other folder."));
        QCOMPARE(message->property("type").toInt(), kError);
        QCOMPARE(label->property("text").toString(), oldFolder);
        saveImage(settings, QStringLiteral("offline-settings-error"));

        // A good folder: the files move. The message goes, and the label shows the new folder.
        const QString newFolder = fixture.data.filePath(QStringLiteral("moved-files"));
        controller.changeFolder(newFolder);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 2, 30'000);
        QVERIFY(finished.at(1).at(0).toBool());
        QVERIFY(finished.at(1).at(2).toString().isEmpty());
        QTRY_COMPARE(label->property("text").toString(), newFolder);
        QTRY_VERIFY(!message->isVisible());
        QVERIFY(controller.songState(kSong) == Offline::Ready);
        QVERIFY(change->isEnabled());

        // The close button of a message hides it, and a later message shows again.
        controller.changeFolder(newFolder + QStringLiteral("/inside"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 3, 15'000);
        QTRY_VERIFY(message->isVisible());
        message->setVisible(false);
        QTRY_VERIFY(!message->isVisible());
        controller.changeFolder(newFolder + QStringLiteral("/inside"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 4, 15'000);
        QTRY_VERIFY(message->isVisible());
    }

    // Case 17: a device in a group cannot switch to offline mode, and the page of the group stays open.
    void aDeviceInAGroupCannotGoOffline()
    {
        UiFixture fixture(configFile("groupoffline"));
        QVERIFY(prepare(fixture));
        QObject *group = groupOf(fixture);
        QVERIFY(group);
        QVERIFY(Testing::invokeR<bool>(group, "host", QStringLiteral("Evening"), QStringLiteral("Evening"), Testing::EnumArg{groupModeTypeName, GroupMode::Equal}));
        QTRY_VERIFY(Testing::prop<bool>(group, "inGroup"));
        QVERIFY(!setManualOffline(fixture, true));
        QVERIFY(!offlineFlag(fixture, "offline"));
        QObject *groupAction = fixture.window->findChild<QObject *>(QStringLiteral("groupAction"));
        QVERIFY(groupAction);
        QVERIFY(groupAction->property("enabled").toBool());
        QVERIFY(Testing::prop<bool>(group, "available"));

        // The check box "Work offline" is off in a group, with a tooltip. A click changes nothing.
        QQuickWindow *settings = openOfflineSettings(fixture);
        QVERIFY(settings);
        QQuickItem *box = itemNamed(settings, QStringLiteral("workOfflineBox"));
        QQuickItem *row = itemNamed(settings, QStringLiteral("workOfflineRow"));
        QVERIFY(box && row);
        QTRY_VERIFY(!box->isEnabled());
        QCOMPARE(row->property("hint").toString(), QStringLiteral("Not available while you are in a group"));
        click(settings, box);
        QVERIFY(!offlineFlag(fixture, "offline"));
        QVERIFY(!box->property("checked").toBool());

        // A request to host in offline mode (before the group) gives the message of the notifier.
        Testing::invoke(group, "leave");
        QTRY_VERIFY(!Testing::prop<bool>(group, "inGroup"));
        QVERIFY(setManualOffline(fixture, true));
        QTRY_VERIFY(!Testing::prop<bool>(group, "available"));
        QSignalSpy messages = signalSpy(fixture.groupNotifierObject(), "message");
        QVERIFY(!Testing::invokeR<bool>(group, "host", QStringLiteral("Evening"), QStringLiteral("Evening"), Testing::EnumArg{groupModeTypeName, GroupMode::Equal}));
        QCOMPARE(messages.count(), 1);
        QCOMPARE(messages.constFirst().constFirst().toString(), QStringLiteral("Listen together is not available in offline mode."));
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
