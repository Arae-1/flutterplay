// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the action "Play similar" in the menus of a song and of an artist, on the page of an artist, and in the menu of the bar.
// The tests use the real QML of the application with the fake server, on the offscreen platform. No test uses a real server.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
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

class TestUiSimilar : public QObject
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

    static QQuickItem *currentPage(QQuickWindow *window)
    {
        auto *stack = window->property("pageStack").value<QObject *>();
        return qobject_cast<QQuickItem *>(stack->property("currentItem").value<QObject *>());
    }

    /// The item with an object name in a menu or in one of its submenus. The items of a menu are not children of the menu in the tree of objects.
    static QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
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

    static QStringList queueIds(UiFixture &fixture)
    {
        QStringList ids;
        QObject *queue = fixture.queueObject();
        const int count = prop<int>(queue, "count");
        for (int row = 0; row < count; ++row) {
            ids.append(invokeR<QVariant>(queue, "item", row).value<Song>().id);
        }
        return ids;
    }

    static Song songWithId(const QString &id)
    {
        Song song;
        song.id = id;
        song.title = QStringLiteral("Song ") + id;
        return song;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void theMenuOfASongPlaysSimilarSongsWithTheSongFirst()
    {
        UiFixture fixture(configFile("song"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.similarSongsAvailable = true;
        QVERIFY(fixture.connectToServer());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window->contentItem(), QStringLiteral("songList"))) != nullptr);
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(menu);
        const Song song = songWithId(QStringLiteral("s2-0-1"));
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(song)), Q_ARG(int, 0)));
        QObject *item = menuItemNamed(fixture.engine, menu, QStringLiteral("playSimilarItem"));
        QVERIFY(item);
        QCOMPARE(item->property("text").toString(), QStringLiteral("Play similar"));
        QVERIFY(item->property("enabled").toBool());
        QCOMPARE(item->property("itemId").toString(), QStringLiteral("s2-0-1"));

        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.similarSongsCalls.size(), 1, 5'000);
        QVERIFY(fixture.server.similarSongsCalls.first().startsWith(QLatin1String("s2-0-1 ")));
        QTRY_VERIFY_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count") > 1, 5'000);
        // The song is first. The answer follows.
        QCOMPARE(queueIds(fixture).first(), QStringLiteral("s2-0-1"));
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("s2-0-1"));
    }

    void theMenuOfAnArtistPlaysSimilarSongs()
    {
        UiFixture fixture(configFile("artist"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.similarSongsAvailable = true;
        QVERIFY(fixture.connectToServer());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));
        QQuickItem *page = nullptr;
        QTRY_VERIFY((page = currentPage(fixture.window)) != nullptr);
        QObject *menu = nullptr;
        QTRY_VERIFY((menu = page->findChild<QObject *>(QStringLiteral("artistMenu"))) != nullptr);
        menu->setProperty("artistId", QStringLiteral("ar1"));
        QObject *item = menuItemNamed(fixture.engine, menu, QStringLiteral("playSimilarItem"));
        QVERIFY(item);
        QCOMPARE(item->property("itemId").toString(), QStringLiteral("ar1"));
        QVERIFY(item->property("enabled").toBool());

        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.similarSongsCalls.size(), 1, 5'000);
        QVERIFY(fixture.server.similarSongsCalls.first().startsWith(QLatin1String("ar1 ")));
        QTRY_VERIFY_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count") > 0, 5'000);
    }

    void thePageOfAnArtistHasTheAction()
    {
        UiFixture fixture(configFile("artistpage"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.similarSongsAvailable = true;
        QVERIFY(fixture.connectToServer());
        // The page of all albums has no such action. The page of an artist has it.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QQuickItem *page = nullptr;
        QTRY_VERIFY((page = currentPage(fixture.window)) != nullptr);
        QObject *albumsAction = page->findChild<QObject *>(QStringLiteral("playSimilarAction"));
        QVERIFY(albumsAction);
        QVERIFY(!albumsAction->property("visible").toBool());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openArtist", Q_ARG(QString, QStringLiteral("ar2")), Q_ARG(QString, QStringLiteral("Artist 2"))));
        QTRY_VERIFY((page = currentPage(fixture.window)) != nullptr && page->property("artistId").toString() == QLatin1String("ar2"));
        QObject *action = page->findChild<QObject *>(QStringLiteral("playSimilarAction"));
        QVERIFY(action);
        QVERIFY(action->property("visible").toBool());
        QVERIFY(action->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(action, "trigger"));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.similarSongsCalls.size(), 1, 5'000);
        QVERIFY(fixture.server.similarSongsCalls.first().startsWith(QLatin1String("ar2 ")));
        QTRY_VERIFY_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count") > 0, 5'000);
    }

    void theMenuOfTheBarUsesTheSongThatPlays()
    {
        UiFixture fixture(configFile("bar"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.similarSongsAvailable = true;
        QVERIFY(fixture.connectToServer());
        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        QObject *item = modeButton->findChild<QObject *>(QStringLiteral("playSimilarItem"));
        QVERIFY(item);
        // No song plays: the item is off.
        QVERIFY(!item->property("enabled").toBool());

        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 2);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "hasSong"), 10'000);
        QTRY_COMPARE(item->property("itemId").toString(), QStringLiteral("s1-0-2"));
        QVERIFY(item->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.similarSongsCalls.size(), 1, 5'000);
        QVERIFY(fixture.server.similarSongsCalls.first().startsWith(QLatin1String("s1-0-2 ")));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(fixture).first(), QStringLiteral("s1-0-2"), 5'000);
        QVERIFY(prop<int>(fixture.queueObject(), "count") > 1);
    }

    void aServerWithNoSimilarSongsGivesTheNoticeAndKeepsTheQueue()
    {
        UiFixture fixture(configFile("none"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "hasSong"), 10'000);
        const QStringList before = queueIds(fixture);
        QSignalSpy messages(fixture.playbackObject(), SIGNAL(message(QString)));

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window->contentItem(), QStringLiteral("songList"))) != nullptr);
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(songWithId(QStringLiteral("s2-0-1")))), Q_ARG(int, 0)));
        QObject *item = menuItemNamed(fixture.engine, menu, QStringLiteral("playSimilarItem"));
        QVERIFY(QMetaObject::invokeMethod(item, "triggered"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 5'000);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("No similar songs found."));
        QCOMPARE(queueIds(fixture), before);
    }

    void offlineModeTurnsTheItemsOff()
    {
        UiFixture fixture(configFile("offline"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.similarSongsAvailable = true;
        QVERIFY(fixture.connectToServer());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openArtist", Q_ARG(QString, QStringLiteral("ar2")), Q_ARG(QString, QStringLiteral("Artist 2"))));
        QQuickItem *page = nullptr;
        QTRY_VERIFY((page = currentPage(fixture.window)) != nullptr && page->property("artistId").toString() == QLatin1String("ar2"));
        QObject *action = page->findChild<QObject *>(QStringLiteral("playSimilarAction"));
        QVERIFY(action->property("enabled").toBool());
        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QObject *barItem = modeButton->findChild<QObject *>(QStringLiteral("playSimilarItem"));
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "hasSong"), 10'000);
        QTRY_VERIFY(barItem->property("enabled").toBool());

        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        QTRY_VERIFY(!action->property("enabled").toBool());
        QTRY_VERIFY(!barItem->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(fixture.window->contentItem(), QStringLiteral("songList"))) != nullptr);
        QObject *menu = list->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(QMetaObject::invokeMethod(menu, "openFor", Q_ARG(QVariant, QVariant::fromValue(songWithId(QStringLiteral("s2-0-1")))), Q_ARG(int, 0)));
        QVERIFY(!menuItemNamed(fixture.engine, menu, QStringLiteral("playSimilarItem"))->property("enabled").toBool());
        QCOMPARE(fixture.server.similarSongsCalls.size(), 0);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSimilar test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uisimilar.moc"
