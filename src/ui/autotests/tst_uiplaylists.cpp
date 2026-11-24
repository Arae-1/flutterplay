// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the playlist interface: the tabs, the dialogs, the menus, and the song actions.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/queue/queuecode.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QAbstractItemModel>
#include <QApplication>
#include <QClipboard>
#include <QIcon>
#include <QJSValue>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

namespace
{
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

/// Find an item in a menu or in one of its submenus by object name.
QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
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

QQuickItem *buttonWithText(QQuickWindow *window, const QString &text)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->isVisible() && item->metaObject()->indexOfProperty("text") >= 0 && item->property("text").toString() == text
            && item->metaObject()->indexOfSignal("clicked()") >= 0) {
            return item;
        }
    }
    return nullptr;
}

void click(QQuickWindow *window, QQuickItem *item)
{
    const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
}
} // namespace

class TestUiPlaylists : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void sidebarAndTabsSwitchBetweenOwnedAndSharedPlaylists()
    {
        UiFixture fixture(configFile("tabs"));
        fixture.server.addPlaylist(QStringLiteral("p-shared"),
                                   QStringLiteral("Sam picks"),
                                   QStringLiteral("sam"),
                                   true,
                                   {QStringLiteral("s1-0-0")});
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, false)));
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("PlaylistsPage"));
        QVERIFY(!window->property("sharedPlaylistsSection").toBool());

        QQuickItem *myList = nullptr;
        QQuickItem *sharedList = nullptr;
        QTRY_VERIFY((myList = itemNamed(window, QStringLiteral("myPlaylistList"))) != nullptr);
        QVERIFY((sharedList = itemNamed(window, QStringLiteral("sharedPlaylistList"))) != nullptr);
        auto *myModel = myList->property("model").value<QAbstractItemModel *>();
        auto *sharedModel = sharedList->property("model").value<QAbstractItemModel *>();
        QVERIFY(myModel && sharedModel);
        QTRY_COMPARE(myModel->rowCount(), 2);
        QTRY_COMPARE(sharedModel->rowCount(), 1);

        QQuickItem *sharedTab = itemNamed(window, QStringLiteral("sharedPlaylistsTab"));
        QVERIFY(sharedTab);
        click(window, sharedTab);
        QTRY_VERIFY(window->property("sharedPlaylistsSection").toBool());
        QVERIFY(sharedList->isVisible());

        QQuickItem *myTab = itemNamed(window, QStringLiteral("myPlaylistsTab"));
        QVERIFY(myTab);
        click(window, myTab);
        QTRY_VERIFY(!window->property("sharedPlaylistsSection").toBool());
        QVERIFY(myList->isVisible());

        // Open the shared tab directly from the window method that the sidebar action uses.
        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, true)));
        QTRY_VERIFY(window->property("sharedPlaylistsSection").toBool());
        QTRY_VERIFY((sharedList = itemNamed(window, QStringLiteral("sharedPlaylistList"))) != nullptr && sharedList->isVisible());
    }

    void createPlaylistFromPlaylistsPage()
    {
        UiFixture fixture(configFile("create"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, false)));
        QQuickItem *myList = nullptr;
        QTRY_VERIFY((myList = itemNamed(window, QStringLiteral("myPlaylistList"))) != nullptr);
        auto *myModel = myList->property("model").value<QAbstractItemModel *>();
        QVERIFY(myModel);
        QTRY_COMPARE(myModel->rowCount(), 2);

        QObject *page = window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *newAction = page->findChild<QObject *>(QStringLiteral("newPlaylistAction"));
        QVERIFY(newAction);
        QVERIFY(QMetaObject::invokeMethod(newAction, "trigger"));

        QQuickItem *nameField = nullptr;
        QQuickItem *publicCheck = nullptr;
        QTRY_VERIFY((nameField = itemNamed(window, QStringLiteral("playlistNameField"))) != nullptr && nameField->isVisible());
        QVERIFY((publicCheck = itemNamed(window, QStringLiteral("playlistPublicCheck"))) != nullptr && publicCheck->isVisible());
        QTest::qWait(600);
        nameField->setProperty("text", QStringLiteral("Road trip"));
        publicCheck->setProperty("checked", true);

        QQuickItem *createButton = nullptr;
        QTRY_VERIFY((createButton = buttonWithText(window, QStringLiteral("Create"))) != nullptr);
        click(window, createButton);

        QTRY_COMPARE(myModel->rowCount(), 3);
        QTRY_COMPARE(prop<int>(fixture.playlistsObject(), "ownedCount"), 3);
    }

    void songMenuAddsSongToExistingAndNewPlaylist()
    {
        UiFixture fixture(configFile("songmenu"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(window, QStringLiteral("songList"))) != nullptr);
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(menu);

        Song song;
        song.id = QStringLiteral("s1-0-2");
        song.title = QStringLiteral("Added song");
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));

        // Add the song to the existing playlist p1.
        QObject *addToP1 = nullptr;
        QTRY_VERIFY((addToP1 = menuItemNamed(fixture.engine, menu, QStringLiteral("addToPlaylist_p1"))) != nullptr);
        QVERIFY(QMetaObject::invokeMethod(addToP1, "triggered"));
        QTRY_COMPARE(invokeR<QVariant>(fixture.playlistsObject(), "playlist", QStringLiteral("p1")).value<Playlist>().songCount, 3);

        // Create a new playlist with the song from the menu.
        QObject *addToNew = menuItemNamed(fixture.engine, menu, QStringLiteral("addToNewPlaylistItem"));
        QVERIFY(addToNew);
        QVERIFY(QMetaObject::invokeMethod(addToNew, "triggered"));

        QQuickItem *nameField = nullptr;
        QTRY_VERIFY((nameField = itemNamed(window, QStringLiteral("playlistNameField"))) != nullptr && nameField->isVisible());
        nameField->setProperty("text", QStringLiteral("Single song list"));
        QVERIFY(QMetaObject::invokeMethod(nameField, "accepted"));

        QTRY_COMPARE(prop<int>(fixture.playlistsObject(), "ownedCount"), 3);
    }

    void ownedPlaylistSupportsReorderingAndRemovalAndSharedPlaylistDoesNot()
    {
        UiFixture fixture(configFile("edit"));
        fixture.server.addPlaylist(QStringLiteral("p-shared"),
                                   QStringLiteral("Sam picks"),
                                   QStringLiteral("sam"),
                                   true,
                                   {QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")});
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        const QVariantMap ownedProps{{QStringLiteral("playlistId"), QStringLiteral("p1")},
                                     {QStringLiteral("title"), QStringLiteral("Favourites mix")}};
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, ownedProps)));

        QObject *page = window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QTRY_VERIFY(page->property("isOwnedPlaylist").toBool());
        QObject *renameAction = page->findChild<QObject *>(QStringLiteral("renamePlaylistAction"));
        QObject *deleteAction = page->findChild<QObject *>(QStringLiteral("deletePlaylistAction"));
        QVERIFY(renameAction && renameAction->property("visible").toBool());
        QVERIFY(deleteAction && deleteAction->property("visible").toBool());

        QQuickItem *list = itemNamed(window, QStringLiteral("songList"));
        QVERIFY(list);
        auto *model = list->property("model").value<QAbstractItemModel *>();
        QVERIFY(model);
        QTRY_COMPARE(model->rowCount(), 2);
        const int idRole = model->roleNames().key("id");
        QCOMPARE(model->data(model->index(0, 0), idRole).toString(), QStringLiteral("s0-0-1"));
        QCOMPARE(model->data(model->index(1, 0), idRole).toString(), QStringLiteral("s0-0-0"));

        // Move the second song up via the song menu.
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(menu);
        QVariant rowItem;
        QVERIFY(QMetaObject::invokeMethod(model, "item", Q_RETURN_ARG(QVariant, rowItem), Q_ARG(int, 1)));
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, rowItem), Q_ARG(int, 1)));

        QObject *moveUp = menuItemNamed(fixture.engine, menu, QStringLiteral("movePlaylistSongUpItem"));
        QObject *removeItem = menuItemNamed(fixture.engine, menu, QStringLiteral("removeFromPlaylistItem"));
        QVERIFY(moveUp && moveUp->property("visible").toBool() && moveUp->property("enabled").toBool());
        QVERIFY(removeItem && removeItem->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(moveUp, "triggered"));
        QTRY_COMPARE(model->data(model->index(0, 0), idRole).toString(), QStringLiteral("s0-0-0"));
        QCOMPARE(model->data(model->index(1, 0), idRole).toString(), QStringLiteral("s0-0-1"));

        // Remove the first song.
        QVERIFY(QMetaObject::invokeMethod(model, "item", Q_RETURN_ARG(QVariant, rowItem), Q_ARG(int, 0)));
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, rowItem), Q_ARG(int, 0)));
        QVERIFY(QMetaObject::invokeMethod(removeItem, "triggered"));
        QTRY_COMPARE(model->rowCount(), 1);
        QCOMPARE(model->data(model->index(0, 0), idRole).toString(), QStringLiteral("s0-0-1"));

        // Open a shared playlist: edit actions and song removal are hidden.
        const QVariantMap sharedProps{{QStringLiteral("playlistId"), QStringLiteral("p-shared")},
                                      {QStringLiteral("title"), QStringLiteral("Sam picks")}};
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, sharedProps)));
        QObject *sharedPage = window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(sharedPage);
        QVERIFY(sharedPage->property("isPlaylist").toBool());
        QVERIFY(!sharedPage->property("isOwnedPlaylist").toBool());
        QVERIFY(!sharedPage->findChild<QObject *>(QStringLiteral("renamePlaylistAction"))->property("visible").toBool());
        QVERIFY(!sharedPage->findChild<QObject *>(QStringLiteral("deletePlaylistAction"))->property("visible").toBool());

        QQuickItem *sharedSongList = sharedPage->findChild<QQuickItem *>(QStringLiteral("songList"));
        QVERIFY(sharedSongList);
        QVERIFY(!sharedSongList->property("editablePlaylist").toBool());
    }

    void copyPlaylistCodeAndImportAsNewPlaylist()
    {
        UiFixture fixture(configFile("code"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QGuiApplication::clipboard()->clear();
        invoke(fixture.playlistsObject(), "copyCode", QStringLiteral("p1"));
        QTRY_VERIFY(QGuiApplication::clipboard()->text().startsWith(QLatin1String("araeplay-playlist:1:")));
        const QString code = QGuiApplication::clipboard()->text();
#if ARAEPLAY_UI_RUST
        const std::string rawCode = code.toStdString();
        QVERIFY(Testing::queue_code_decode_ok(::rust::Str(rawCode)));
        const auto rawName = Testing::queue_code_decode_name(::rust::Str(rawCode));
        QCOMPARE(QString::fromUtf8(rawName.data(), static_cast<qsizetype>(rawName.size())), QStringLiteral("Favourites mix"));
        QStringList decodedIds;
        for (const auto &id : Testing::queue_code_decode_ids(::rust::Str(rawCode))) {
            decodedIds.append(QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size())));
        }
        QCOMPARE(decodedIds, (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
#else
        const QueueCode::Decoded decoded = QueueCode::decode(code);
        QVERIFY(decoded.ok());
        QCOMPARE(decoded.name, QStringLiteral("Favourites mix"));
        QCOMPARE(decoded.ids, (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
#endif

        QVERIFY(QMetaObject::invokeMethod(window, "openPlaylistsPage", Q_ARG(bool, false)));
        QObject *page = window->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
        QVERIFY(page);
        QObject *importAction = page->findChild<QObject *>(QStringLiteral("importPlaylistAction"));
        QVERIFY(importAction);
        QVERIFY(QMetaObject::invokeMethod(importAction, "trigger"));

        QQuickItem *codeField = nullptr;
        QTRY_VERIFY((codeField = itemNamed(window, QStringLiteral("queueCodeField"))) != nullptr && codeField->isVisible());
        QTest::qWait(600);
        codeField->setProperty("text", code);
        QQuickItem *loadButton = nullptr;
        QTRY_VERIFY((loadButton = buttonWithText(window, QStringLiteral("Load"))) != nullptr);
        click(window, loadButton);

        QQuickItem *saveAsPlaylistButton = nullptr;
        QTRY_VERIFY((saveAsPlaylistButton = itemNamed(window, QStringLiteral("queueSaveAsPlaylistButton"))) != nullptr
                    && saveAsPlaylistButton->isVisible());
        QTest::qWait(300);
        click(window, saveAsPlaylistButton);

        QQuickItem *nameField = nullptr;
        QTRY_VERIFY((nameField = itemNamed(window, QStringLiteral("playlistNameField"))) != nullptr && nameField->isVisible());
        QCOMPARE(nameField->property("text").toString(), QStringLiteral("Favourites mix"));
        nameField->setProperty("text", QStringLiteral("Imported mix"));
        QVERIFY(QMetaObject::invokeMethod(nameField, "accepted"));

        QTRY_COMPARE(prop<int>(fixture.playlistsObject(), "ownedCount"), 3);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiPlaylists test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiplaylists.moc"
