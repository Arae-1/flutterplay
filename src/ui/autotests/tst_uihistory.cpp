// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the page "History". The tests use the real QML of the application with the fake server, on the offscreen platform.
// A test acts as the user does: clicks on the entry of the sidebar, on the sort control, and on the buttons of the page, and double clicks on a row.
// The plays go straight into the library cache of the fixture, because a real play of 100 seconds is too long for a test (tst_scrobbler plays songs).
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/library/playhistorystore.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QDateTime>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
#if ARAEPLAY_UI_RUST
namespace TestSortField = Testing::SortField;
#else
namespace TestSortField = Araeplay::SortField;
#endif

class TestUiHistory : public QObject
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
        if (!root) {
            return nullptr;
        }
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    /// The visible items below an item that show a text. A day heading is such an item.
    static QStringList visibleTexts(QQuickItem *root, const QStringList &wanted)
    {
        QStringList found;
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            const QString text = item->property("text").toString();
            if (item->isVisible() && item->width() > 0 && wanted.contains(text) && !found.contains(text)) {
                found.append(text);
            }
        }
        return found;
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

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static bool shows(QQuickItem *item)
    {
        return item && item->isVisible() && item->width() > 0 && item->height() > 0;
    }

    static Song songOf(const QString &id, const QString &title)
    {
        Song song;
        song.id = id;
        song.title = title;
        song.artistId = QStringLiteral("ar0");
        song.artistName = QStringLiteral("Artist 0000");
        song.albumId = QStringLiteral("al0-0");
        song.albumName = QStringLiteral("Album 0000-0");
        song.durationMs = 200'000;
        return song;
    }

    /// Write plays to the history of the fixture and tell the models. This is a C++ only helper: it uses the library store of the session.
    static void addPlays(UiFixture &fixture, const QList<QPair<Song, qint64>> &plays)
    {
#if ARAEPLAY_UI_RUST
        for (const auto &play : plays) {
            const std::string songId = play.first.id.toStdString();
            const std::string title = play.first.title.toStdString();
            const std::string artistId = play.first.artistId.toStdString();
            const std::string artistName = play.first.artistName.toStdString();
            const std::string albumId = play.first.albumId.toStdString();
            const std::string albumName = play.first.albumName.toStdString();
            QVERIFY(Testing::history_add_play(::rust::Str(songId),
                                              ::rust::Str(title),
                                              ::rust::Str(artistId),
                                              ::rust::Str(artistName),
                                              ::rust::Str(albumId),
                                              ::rust::Str(albumName),
                                              play.first.durationMs,
                                              play.second));
        }
        QVERIFY(Testing::library_notify());
#else
        bool done = false;
        fixture.cppOnlySession().library()->run<bool>(
            [plays](LibraryStore &store) {
                bool ok = true;
                for (const auto &play : plays) {
                    ok = PlayHistoryStore(store).add(play.first, play.second) && ok;
                }
                return ok;
            },
            &fixture.cppOnlySession(),
            [&done, library = fixture.cppOnlySession().library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QVERIFY(QTest::qWaitFor([&done]() { return done; }, 5000));
#endif
    }

    /// Open the page by a click on the entry of the sidebar. The entry is an action of the drawer.
    static void openHistory(UiFixture &fixture)
    {
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("HistoryPage"))));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("HistoryPage"));
    }

    static QQuickItem *historyList(UiFixture &fixture)
    {
        return itemNamed(currentPage(fixture.window), QStringLiteral("historyList"));
    }

    static QObject *modelOf(QQuickItem *list)
    {
        return list->property("model").value<QObject *>();
    }

    /// The ids of the songs in the rows of the list, in the order of the rows.
    static QStringList idsOf(QQuickItem *list)
    {
        QStringList ids;
        auto *model = qobject_cast<QAbstractItemModel *>(modelOf(list));
        const int role = model->roleNames().key("id");
        for (int row = 0; row < model->rowCount(); ++row) {
            ids.append(model->data(model->index(row, 0), role).toString());
        }
        return ids;
    }

    static QQuickItem *rowOf(QQuickItem *list, int row)
    {
        QQuickItem *item = nullptr;
        QMetaObject::invokeMethod(list, "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, row));
        return item;
    }

    static QObject *actionNamed(QQuickItem *page, const QString &name)
    {
        return page->findChild<QObject *>(name);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void theSidebarHasTheEntryAndAnEmptyHistoryShowsTheText()
    {
        UiFixture fixture(configFile("empty"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        // The entry is in the sidebar after "Favorites". Its action opens the page.
        fixture.engine.globalObject().setProperty(QStringLiteral("testWindow"), fixture.engine.newQObject(fixture.window));
        const QJSValue names = fixture.engine.evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return !a.separator; }).map(function(a) { return a.text; }).join('|')"));
        QVERIFY(names.toString().contains(QStringLiteral("Favorites|History|Statistics|Listen together")));
        fixture.engine.evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return a.text === 'History'; })[0].trigger()"));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("HistoryPage"));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_VERIFY(shows(itemNamed(currentPage(fixture.window), QStringLiteral("historyPlaceholder"))));
        QCOMPARE(modelOf(list)->property("count").toInt(), 0);
        // With no play the buttons of the page are off.
        QVERIFY(!actionNamed(currentPage(fixture.window), QStringLiteral("clearHistoryAction"))->property("enabled").toBool());
        QVERIFY(!actionNamed(currentPage(fixture.window), QStringLiteral("playHistoryAction"))->property("enabled").toBool());
    }

    void thePlaysAreInGroupsOfADayNewestFirst()
    {
        UiFixture fixture(configFile("days"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        const QDateTime now = QDateTime::currentDateTime();
        addPlays(fixture,
                 {{songOf(QStringLiteral("s0-0-0"), QStringLiteral("Old song")), now.addDays(-40).toMSecsSinceEpoch()},
                  {songOf(QStringLiteral("s0-0-1"), QStringLiteral("Yesterday song")), now.addDays(-1).toMSecsSinceEpoch()},
                  {songOf(QStringLiteral("s0-0-2"), QStringLiteral("Early song")), now.toMSecsSinceEpoch() - 2000},
                  {songOf(QStringLiteral("s0-0-3"), QStringLiteral("Late song")), now.toMSecsSinceEpoch()}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 4);
        QCOMPARE(idsOf(list), (QStringList{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        // The groups: today, yesterday, and an older day with its date. The headings show for the rows that the view builds.
        QTRY_VERIFY(visibleTexts(list, {QStringLiteral("Today"), QStringLiteral("Yesterday")}).size() == 2);
        QVERIFY(modelOf(list)->property("grouped").toBool());
        // The row shows the time of the play, and the names are links.
        QQuickItem *first = nullptr;
        QTRY_VERIFY((first = rowOf(list, 0)) != nullptr);
        QQuickItem *time = itemNamed(first, QStringLiteral("historyTime"));
        QVERIFY(time);
        QVERIFY(!time->property("text").toString().isEmpty());
        QVERIFY(itemNamed(first, QStringLiteral("songTitleLink")));
        QVERIFY(itemNamed(first, QStringLiteral("songSourceLine")));
        // With ARAEPLAY_SHOT_DIR set, the test saves an image of the page.
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QTest::qWait(700);
            QVERIFY(fixture.window->grabWindow().save(QDir(directory).filePath(QStringLiteral("HistoryPage.png"))));
        }
    }

    void theSortControlOffersTimeAndTheFieldsAndTakesAwayTheGroups()
    {
        UiFixture fixture(configFile("sort"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays(fixture,
                 {{songOf(QStringLiteral("s0-0-2"), QStringLiteral("Charlie")), now - 3000},
                  {songOf(QStringLiteral("s0-0-0"), QStringLiteral("Alpha")), now - 2000},
                  {songOf(QStringLiteral("s0-0-1"), QStringLiteral("Bravo")), now - 1000}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 3);
        QCOMPARE(idsOf(list), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2")}));

        QQuickItem *box = itemNamed(currentPage(fixture.window), QStringLiteral("sortFieldBox"));
        QVERIFY(box);
        // The first field is the time, and the order is the newest first. The box lists the time and the fields of a song.
        QCOMPARE(box->property("currentText").toString(), QStringLiteral("Time"));
        QCOMPARE(box->property("count").toInt(), 6);
        QVERIFY(prop<SortSpec>(fixture.settingsObject(), "historySort").isEmpty());

        // Down: the field "title". The direction stays: the newest first was the descending order, so the titles come from Z to A.
        // The rows lose their day groups.
        box->forceActiveFocus();
        QTest::keyClick(fixture.window, Qt::Key_Down);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "historySort"), (SortSpec{TestSortField::Title, true}));
        QTRY_COMPARE(idsOf(list), (QStringList{QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        QVERIFY(!modelOf(list)->property("grouped").toBool());
        QTRY_VERIFY(visibleTexts(list, {QStringLiteral("Today")}).isEmpty());
        // The row shows the date and the time, because no heading says the day.
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QVERIFY(itemNamed(row, QStringLiteral("historyTime"))->property("text").toString().size() > 6);

        // The button of the direction.
        QQuickItem *direction = itemNamed(currentPage(fixture.window), QStringLiteral("sortDirectionButton"));
        QVERIFY(direction);
        click(fixture.window, direction);
        QTRY_COMPARE(prop<SortSpec>(fixture.settingsObject(), "historySort"), (SortSpec{TestSortField::Title, false}));
        QTRY_COMPARE(idsOf(list), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));
    }

    void aDoubleClickPlaysTheListFromTheRow()
    {
        UiFixture fixture(configFile("play"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays(fixture,
                 {{songOf(QStringLiteral("s0-0-0"), QStringLiteral("One")), now - 3000},
                  {songOf(QStringLiteral("s0-0-1"), QStringLiteral("Two")), now - 2000},
                  {songOf(QStringLiteral("s0-0-2"), QStringLiteral("Three")), now - 1000}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 3);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 1)) != nullptr);

        // One click selects. A double click plays: the queue is the list in the order of the rows, and the song of the row plays.
        click(fixture.window, row);
        QTest::qWait(400);
        QCOMPARE(prop<int>(fixture.queueObject(), "count"), 0);
        QTest::mouseDClick(fixture.window, Qt::LeftButton, Qt::NoModifier, row->mapToScene(QPointF(row->width() / 2, row->height() / 2)).toPoint());
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 3, 5'000);
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("s0-0-1"));
        QCOMPARE(invokeR<QVariant>(fixture.queueObject(), "item", 0).value<Song>().id, QStringLiteral("s0-0-2"));
        QCOMPARE(invokeR<QVariant>(fixture.queueObject(), "item", prop<int>(fixture.queueObject(), "count") - 1).value<Song>().id, QStringLiteral("s0-0-0"));

        // The action "Play" of the page plays from the first row.
        invoke(fixture.queueObject(), "clear");
        QVERIFY(QMetaObject::invokeMethod(actionNamed(currentPage(fixture.window), QStringLiteral("playHistoryAction")), "trigger"));
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.queueObject(), "count"), 3, 5'000);
        QCOMPARE(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("s0-0-2"));
    }

    void aSongThatTheServerRemovedStaysInTheList()
    {
        UiFixture fixture(configFile("removed"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        addPlays(fixture, {{songOf(QStringLiteral("gone-1"), QStringLiteral("A removed song")), QDateTime::currentMSecsSinceEpoch()}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 1);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QCOMPARE(itemNamed(row, QStringLiteral("songTitleLink"))->property("text").toString(), QStringLiteral("A removed song"));
    }

    void clearAsksFirstAndThenRemovesAllPlays()
    {
        UiFixture fixture(configFile("clear"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays(fixture, {{songOf(QStringLiteral("s0-0-0"), QStringLiteral("One")), now - 2000}, {songOf(QStringLiteral("s0-0-1"), QStringLiteral("Two")), now - 1000}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 2);
        QQuickItem *page = currentPage(fixture.window);
        QObject *clear = actionNamed(page, QStringLiteral("clearHistoryAction"));
        QVERIFY(clear->property("enabled").toBool());
        QObject *dialog = page->findChild<QObject *>(QStringLiteral("clearHistoryDialog"));
        QVERIFY(dialog);

        // The action asks first. Cancel keeps the plays.
        QVERIFY(QMetaObject::invokeMethod(clear, "trigger"));
        QTRY_VERIFY(dialog->property("visible").toBool());
        QCOMPARE(modelOf(list)->property("count").toInt(), 2);
        QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTest::qWait(200);
        QCOMPARE(modelOf(list)->property("count").toInt(), 2);

        // The confirmation removes all plays, and the page shows the text for an empty history.
        QVERIFY(QMetaObject::invokeMethod(clear, "trigger"));
        QTRY_VERIFY(dialog->property("visible").toBool());
        QObject *confirm = dialog->findChild<QObject *>(QStringLiteral("clearHistoryConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 0);
        QTRY_VERIFY(!dialog->property("visible").toBool());
        QTRY_VERIFY(shows(itemNamed(page, QStringLiteral("historyPlaceholder"))));
        QVERIFY(!clear->property("enabled").toBool());
    }

    void theListShowsInOfflineModeAndDimsTheSongsThatCannotPlay()
    {
        UiFixture fixture(configFile("offline"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        addPlays(fixture, {{songOf(QStringLiteral("s0-0-0"), QStringLiteral("One")), QDateTime::currentMSecsSinceEpoch()}});
        openHistory(fixture);
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = historyList(fixture)) != nullptr);
        QTRY_COMPARE(modelOf(list)->property("count").toInt(), 1);
        QQuickItem *row = nullptr;
        QTRY_VERIFY((row = rowOf(list, 0)) != nullptr);
        QCOMPARE(row->opacity(), 1.0);

        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        // The row stays, and it is dim: no pin holds the song.
        QTRY_COMPARE(row->opacity(), 0.5);
        QCOMPARE(modelOf(list)->property("count").toInt(), 1);
        QVERIFY(!shows(itemNamed(currentPage(fixture.window), QStringLiteral("historyPlaceholder"))));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiHistory test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uihistory.moc"
