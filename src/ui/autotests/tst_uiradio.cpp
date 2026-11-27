// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the radio page, dialog, playback, and bar guards. The tests use the real QML of the application with the fake server, on the offscreen platform.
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
using namespace Flutterplay::Testing;

class TestUiRadio : public QObject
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

    static QQuickItem *anyItemNamed(QQuickItem *root, const QString &name)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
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

    static QObject *findMenuItemInButton(QQmlApplicationEngine &engine, QObject *btn, const QString &name)
    {
        const QJSValue finder = engine.evaluate(QStringLiteral(
            "(function(btn, name) {"
            "  for (var i = 0; i < btn.data.length; ++i) {"
            "    var child = btn.data[i];"
            "    if (child && child.count !== undefined) {"
            "      for (var j = 0; j < child.count; ++j) {"
            "        var m = child.itemAt(j);"
            "        if (m && m.objectName === name) return m;"
            "      }"
            "    }"
            "  }"
            "  return null;"
            "})"));
        return finder.call({engine.newQObject(btn), name}).toQObject();
    }

    static QObject *findMenuItem(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
    {
        const QJSValue finder = engine.evaluate(QStringLiteral(
            "(function(menu, name) {"
            "  for (var i = 0; i < menu.count; ++i) {"
            "    var item = menu.itemAt(i);"
            "    if (item && item.objectName === name) return item;"
            "    if (item && item.subMenu && item.subMenu.objectName === name) return item.subMenu;"
            "  }"
            "  return null;"
            "})"));
        return finder.call({engine.newQObject(menu), name}).toQObject();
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
        fixture.engine.evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return a.text === 'Radio'; })[0].trigger()"));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("RadioPage"));

        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);
        QTRY_VERIFY(itemNamed(page, QStringLiteral("radioStationsList")) != nullptr);
        QTRY_VERIFY(itemNamed(page, QStringLiteral("radioPlaceholder")) != nullptr);
        QCOMPARE(prop<int>(fixture.radioStationsObject(), "count"), 0);
    }

    void addEditAndDeleteStationThroughDialogs()
    {
        UiFixture fixture(configFile("crud"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("RadioPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);

        auto *addAction = page->findChild<QObject *>(QStringLiteral("addRadioStationAction"));
        QVERIFY(addAction);
        QVERIFY(addAction->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(addAction, "trigger"));

        auto *dialog = page->findChild<QObject *>(QStringLiteral("radioStationDialog"));
        QVERIFY(dialog);
        QTRY_VERIFY(dialog->property("opened").toBool());

        auto *nameField = dialog->findChild<QQuickItem *>(QStringLiteral("radioNameField"));
        auto *streamField = dialog->findChild<QQuickItem *>(QStringLiteral("radioStreamUrlField"));
        auto *homeField = dialog->findChild<QQuickItem *>(QStringLiteral("radioHomePageUrlField"));
        auto *saveAction = dialog->findChild<QObject *>(QStringLiteral("radioStationSaveAction"));
        QVERIFY(nameField && streamField && homeField && saveAction);
        QVERIFY(!saveAction->property("enabled").toBool());

        // Invalid stream URL shows hint and keeps Save disabled.
        nameField->setProperty("text", QStringLiteral("Chill Radio"));
        streamField->setProperty("text", QStringLiteral("ftp://chill.example/live"));
        QTRY_VERIFY(itemNamed(fixture.window->contentItem(), QStringLiteral("radioStreamUrlHint")) != nullptr);
        QVERIFY(!saveAction->property("enabled").toBool());

        // Valid fields enable Save and add the station.
        streamField->setProperty("text", QStringLiteral("https://chill.example/live"));
        homeField->setProperty("text", QStringLiteral("https://chill.example"));
        QTRY_VERIFY(saveAction->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(saveAction, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.radioStationsObject(), "count"), 1, 15'000);
        QQuickItem *list = itemNamed(page, QStringLiteral("radioStationsList"));
        QVERIFY(list);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QCOMPARE(itemNamed(row, QStringLiteral("radioNameLabel"))->property("text").toString(), QStringLiteral("Chill Radio"));
        QCOMPARE(itemNamed(row, QStringLiteral("radioStreamUrlLabel"))->property("text").toString(), QStringLiteral("https://chill.example/live"));
        QVERIFY(itemNamed(row, QStringLiteral("radioHomePageLink")) != nullptr);

        // Edit the station and clear the homepage URL.
        QQuickItem *editButton = itemNamed(row, QStringLiteral("radioEditButton"));
        QVERIFY(editButton);
        click(fixture.window, editButton);
        QTRY_VERIFY(dialog->property("opened").toBool());
        QCOMPARE(nameField->property("text").toString(), QStringLiteral("Chill Radio"));
        nameField->setProperty("text", QStringLiteral("Chill Radio HD"));
        homeField->setProperty("text", QString());
        QTRY_VERIFY(saveAction->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(saveAction, "trigger"));
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QTRY_COMPARE_WITH_TIMEOUT(fixture.server.radioStations.first().name, QStringLiteral("Chill Radio HD"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(itemNamed(rowOf(list, 0), QStringLiteral("radioNameLabel"))->property("text").toString() == QStringLiteral("Chill Radio HD"),
                                 15'000);
        QCOMPARE(itemNamed(rowOf(list, 0), QStringLiteral("radioHomePageLink")), nullptr);

        // Delete the station.
        QQuickItem *deleteButton = itemNamed(rowOf(list, 0), QStringLiteral("radioDeleteButton"));
        QVERIFY(deleteButton);
        click(fixture.window, deleteButton);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.radioStationsObject(), "count"), 0, 15'000);
        QTRY_VERIFY(itemNamed(page, QStringLiteral("radioPlaceholder")) != nullptr);
    }

    void playStationViaButtonAndEnterAndCheckBarGuards()
    {
        MockHttpServer radioServer;
        QVERIFY(radioServer.start());
        QByteArray audioData;
        {
            QTemporaryDir dir;
            QVERIFY(dir.isValid());
            const QString path = dir.filePath(QStringLiteral("radio.wav"));
            QVERIFY(writeClickTrack(path, 30));
            QFile file(path);
            QVERIFY(file.open(QIODevice::ReadOnly));
            audioData = file.readAll();
        }
        radioServer.setHandler([audioData](const MockRequest &) {
            MockResponse response;
            response.contentType = "audio/wav";
            response.body = audioData;
            return response;
        });

        UiFixture fixture(configFile("play"));
        const QString streamUrl = radioServer.url().toString() + QStringLiteral("/live.wav");
        fixture.server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), streamUrl, QStringLiteral("https://jazz.example"), {}});
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("RadioPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(page, QStringLiteral("radioStationsList"))) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.radioStationsObject(), "count"), 1, 15'000);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);

        // Play using the row play button.
        QQuickItem *playButton = itemNamed(row, QStringLiteral("radioPlayButton"));
        QVERIFY(playButton);
        click(fixture.window, playButton);
        QTRY_COMPARE_WITH_TIMEOUT(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("r1"), 15'000);
        QVERIFY(prop<Song>(fixture.controllerObject(), "currentSong").isRadio());
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!radioServer.requests().isEmpty(), 15'000);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/stream")), 0);

        // Verify bar seek slider, favorite button, and mode menu guards.
        QQuickItem *seekBar = itemNamed(fixture.window->contentItem(), QStringLiteral("barSeekBar"));
        QVERIFY(seekBar);
        QQuickItem *slider = nullptr;
        for (QQuickItem *child : itemsBelow(seekBar)) {
            if (QString::fromLatin1(child->metaObject()->className()).contains(QLatin1String("Slider"))) {
                slider = child;
                break;
            }
        }
        QVERIFY(slider);
        QTRY_VERIFY(!slider->isEnabled());

        QQuickItem *favButton = anyItemNamed(fixture.window->contentItem(), QStringLiteral("barFavoriteButton"));
        QVERIFY(favButton);
        QVERIFY(!favButton->isVisible() || !favButton->isEnabled());

        auto *modeButton = fixture.window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        QObject *playSimilar = findMenuItemInButton(fixture.engine, modeButton, QStringLiteral("playSimilarItem"));
        QObject *bookmarkPos = findMenuItemInButton(fixture.engine, modeButton, QStringLiteral("bookmarkPositionItem"));
        QVERIFY(playSimilar && bookmarkPos);
        QVERIFY(!playSimilar->property("enabled").toBool());
        QVERIFY(!bookmarkPos->property("enabled").toBool());

        // Check SongMenu guards in the queue panel.
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QQuickItem *queueList = nullptr;
        QTRY_VERIFY((queueList = itemNamed(fixture.window->contentItem(), QStringLiteral("queueList"))) != nullptr);
        auto *songMenu = queueList->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(songMenu);
        QVERIFY(QMetaObject::invokeMethod(songMenu, "openFor", Q_ARG(QVariant, invokeR<QVariant>(fixture.queueObject(), "item", 0)), Q_ARG(int, 0)));
        QObject *menuSimilar = findMenuItem(fixture.engine, songMenu, QStringLiteral("playSimilarItem"));
        QObject *menuPlaylist = findMenuItem(fixture.engine, songMenu, QStringLiteral("addToPlaylistMenu"));
        QObject *menuFavorite = findMenuItem(fixture.engine, songMenu, QStringLiteral("favoriteMenuItem"));
        QObject *menuRating = findMenuItem(fixture.engine, songMenu, QStringLiteral("ratingMenu"));
        QObject *menuOffline = findMenuItem(fixture.engine, songMenu, QStringLiteral("offlineMenuItem"));
        QVERIFY(menuSimilar && menuPlaylist && menuFavorite && menuRating && menuOffline);
        QVERIFY(!menuSimilar->property("enabled").toBool());
        QVERIFY(!menuPlaylist->property("enabled").toBool());
        QVERIFY(!menuFavorite->property("enabled").toBool());
        QVERIFY(!menuRating->property("enabled").toBool());
        QVERIFY(!menuOffline->property("visible").toBool());
        QTest::keyClick(fixture.window, Qt::Key_Escape);

        // Stop playback and start again with Return on the list row.
        invoke(fixture.controllerObject(), "stop");
        QTRY_VERIFY_WITH_TIMEOUT(!prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        list->setProperty("currentIndex", 0);
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        row->forceActiveFocus();
        QTRY_VERIFY(row->hasActiveFocus());
        QTest::keyClick(fixture.window, Qt::Key_Return);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "playing"), 15'000);
    }

    void offlineModeAndGroupDisableControlsWithTooltips()
    {
        UiFixture fixture(configFile("offlinegroup"));
        fixture.server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), QStringLiteral("https://jazz.example/live"), {}, {}});
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("RadioPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(page, QStringLiteral("radioStationsList"))) != nullptr);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.radioStationsObject(), "count"), 1, 15'000);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);

        // A read can still be in flight after the first list: its answer resets the model and replaces the delegates.
        // The test waits for that read and looks the row up again, so it never holds a delegate that the model replaces.
        QTRY_VERIFY(!prop<bool>(fixture.radioStationsObject(), "loading"));
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        QTRY_VERIFY(!prop<bool>(fixture.radioStationsObject(), "loading"));
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);

        auto *addAction = page->findChild<QObject *>(QStringLiteral("addRadioStationAction"));
        QVERIFY(addAction);
        QTRY_VERIFY(!addAction->property("enabled").toBool());
        QCOMPARE(addAction->property("tooltip").toString(), QStringLiteral("Not available in offline mode"));

        for (const char *name : {"radioPlayButton", "radioEditButton", "radioDeleteButton"}) {
            QQuickItem *button = itemNamed(row, QString::fromLatin1(name));
            QVERIFY(button);
            QTRY_VERIFY(!button->isEnabled());
            QCOMPARE(toolTipText(button), QStringLiteral("Not available in offline mode"));
        }

        // Go online and start a group: play is disabled with group tooltip.
        invoke(child(fixture.sessionObject(), "offlineMode"), "goOnline");
        QTRY_VERIFY(!prop<bool>(child(fixture.sessionObject(), "offlineMode"), "offline"));
        QVERIFY(invokeR<bool>(child(fixture.playbackObject(), "group"), "host", QStringLiteral("Room"), QStringLiteral("Host"), EnumArg{groupModeTypeName, GroupMode::Equal}, quint16(0)));
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(child(fixture.playbackObject(), "group"), "inGroup"), 15'000);

        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QQuickItem *playButton = itemNamed(row, QStringLiteral("radioPlayButton"));
        QVERIFY(playButton);
        QTRY_VERIFY(!playButton->isEnabled());
        QCOMPARE(toolTipText(playButton), QStringLiteral("Not available in a group"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiRadio test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiradio.moc"
