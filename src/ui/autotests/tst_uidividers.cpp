// SPDX-License-Identifier: GPL-3.0-or-later
#include "layoutcheck.h"
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Flutterplay;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;

/// The dividers between the columns of the application: the sidebars, the side panel, and the pages of the page stack.
/// The test drags each divider, and it checks the width, the saved width, the reset, and the keys. At the limits of every
/// divider and of the window, no item may reach beyond the window, and Qt may not log a binding loop.
class TestUiDividers : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static QStringList &loops()
    {
        static QStringList messages;
        return messages;
    }

    static QtMessageHandler &previousHandler()
    {
        static QtMessageHandler handler = nullptr;
        return handler;
    }

    static QQuickItem *find(QQuickItem *item, const QString &name)
    {
        if (item->objectName() == name && item->isVisible()) {
            return item;
        }
        const auto children = item->childItems();
        for (QQuickItem *child : children) {
            if (QQuickItem *found = find(child, name)) {
                return found;
            }
        }
        return nullptr;
    }

    static QObject *sidebar(QQuickWindow *window)
    {
        return window->property("globalDrawer").value<QObject *>();
    }

    static int width(const QObject *object)
    {
        return qRound(object->property("width").toDouble());
    }

    static QPoint center(const QQuickItem *item)
    {
        return item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
    }

    /// The user presses the handle, moves the pointer to the x position "sceneX" and releases it.
    static void dragTo(QQuickWindow *window, const QString &handleName, int sceneX)
    {
        QQuickItem *handle = find(window->contentItem(), handleName);
        QVERIFY2(handle, qPrintable(handleName));
        const QPoint start = center(handle);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, start);
        for (int step = 1; step <= 4; ++step) {
            QTest::mouseMove(window, QPoint(start.x() + (sceneX - start.x()) * step / 4, start.y()));
        }
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier, QPoint(sceneX, start.y()));
        QTest::qWait(50);
    }

    static void dragBy(QQuickWindow *window, const QString &handleName, int dx)
    {
        QQuickItem *handle = find(window->contentItem(), handleName);
        QVERIFY2(handle, qPrintable(handleName));
        dragTo(window, handleName, center(handle).x() + dx);
    }

    static void doubleClick(QQuickWindow *window, const QString &handleName)
    {
        QQuickItem *handle = find(window->contentItem(), handleName);
        QVERIFY2(handle, qPrintable(handleName));
        QTest::mouseDClick(window, Qt::LeftButton, Qt::NoModifier, center(handle));
        QTest::qWait(50);
    }

    static QQuickItem *pageStack(QQuickWindow *window)
    {
        return window->property("pageStack").value<QQuickItem *>();
    }

    /// The widths of the sidebar, the pages, and the panel at ten turns of the event loop. They must be the same all the time.
    static bool stable(QQuickWindow *window, const QString &what)
    {
        QTest::qWait(700);
        const QObject *drawer = sidebar(window);
        const QObject *panel = window->property("contextDrawer").value<QObject *>();
        auto snapshot = [&]() {
            QList<int> widths{width(drawer), width(panel)};
            if (const QQuickItem *handle = find(window->contentItem(), QStringLiteral("resizeHandle_PageHomePage"))) {
                widths << width(handle->parentItem());
            }
            return widths;
        };
        const QList<int> before = snapshot();
        for (int turn = 0; turn < 10; ++turn) {
            QTest::qWait(20);
            if (snapshot() != before) {
                qWarning("%s: a width changes after it settled", qPrintable(what));
                return false;
            }
        }
        return true;
    }

    /// No item reaches beyond the window, and Qt has logged no binding loop.
    static void checkFit(QQuickWindow *window, const QString &name)
    {
        QTest::qWait(500);
        const QStringList clipped = LayoutCheck::clippedItems(window->contentItem(), QRectF(0, 0, window->width(), window->height()));
        QVERIFY2(clipped.isEmpty(), qPrintable(name + QLatin1Char('\n') + clipped.join(QLatin1Char('\n'))));
        QVERIFY2(loops().isEmpty(), qPrintable(name + QLatin1Char('\n') + loops().join(QLatin1Char('\n'))));
    }

    static void openAlbumPage(QQuickWindow *window)
    {
        QVERIFY(QMetaObject::invokeMethod(window, "openAlbum", Q_ARG(QString, QStringLiteral("al0-0")), Q_ARG(QString, QStringLiteral("Album")), Q_ARG(QString, QString())));
        QTest::qWait(500);
    }

    static void openPage(QQuickWindow *window, const QString &page)
    {
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
        QTest::qWait(300);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(qEnvironmentVariable("FLUTTERPLAY_ICON_THEME", QStringLiteral("breeze")));
        previousHandler() = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &context, const QString &message) {
            if (message.contains(QLatin1String("loop"), Qt::CaseInsensitive)) {
                loops() << message;
            }
            if (previousHandler()) {
                previousHandler()(type, context, message);
            }
        });
    }

    void init()
    {
        loops().clear();
    }

    /// No test may leave a binding loop in the log.
    void cleanup()
    {
        QVERIFY2(loops().isEmpty(), qPrintable(loops().join(QLatin1Char('\n'))));
    }

    void sidebarResizes()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("sidebar")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QTest::qWait(700);
        const QString name = QStringLiteral("resizeHandle_Sidebar");
        QObject *drawer = sidebar(window);
        const int standard = width(drawer);
        const int minimum = qRound(find(window->contentItem(), name)->property("minimumWidth").toDouble());
        QVERIFY(minimum > 0);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")), 0);
        QCOMPARE(find(window->contentItem(), name)->childItems().last()->cursor().shape(), Qt::SplitHCursor);

        // A drag to the right makes the sidebar wider, and the setting keeps the width.
        dragBy(window, name, 60);
        QTRY_COMPARE(width(drawer), standard + 60);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")), standard + 60);
        QVERIFY(stable(window, QStringLiteral("sidebar drag")));

        // The limits: the sidebar leaves the page its minimum width at most, and it has its minimum width at least.
        const int maximum = qRound(find(window->contentItem(), name)->property("maximumWidth").toDouble());
        QCOMPARE(maximum, window->width() - qRound(drawer->property("minimumPageWidth").toDouble()));
        dragTo(window, name, window->width() - 1);
        QTRY_COMPARE(width(drawer), maximum);
        QVERIFY(stable(window, QStringLiteral("sidebar maximum")));
        dragTo(window, name, 1);
        QTRY_COMPARE(width(drawer), minimum);
        QVERIFY(stable(window, QStringLiteral("sidebar minimum")));

        // The keys change the width. The right key makes the sidebar wider.
        QQuickItem *handle = find(window->contentItem(), name);
        handle->forceActiveFocus();
        QVERIFY(handle->hasActiveFocus());
        const int step = handle->property("keyStep").toInt();
        QTest::keyClick(window, Qt::Key_Right);
        QTRY_COMPARE(width(drawer), minimum + step);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")), minimum + step);
        QTest::keyClick(window, Qt::Key_Left);
        QTRY_COMPARE(width(drawer), minimum);

        // A double click sets the default width again.
        doubleClick(window, name);
        QTRY_COMPARE(width(drawer), standard);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")), 0);
        QVERIFY(stable(window, QStringLiteral("sidebar reset")));

        // A narrow window collapses the sidebar, and the handle goes away with it.
        dragBy(window, name, 80);
        window->resize(window->minimumWidth(), 700);
        QTest::qWait(700);
        QVERIFY(!find(window->contentItem(), name));
        checkFit(window, QStringLiteral("sidebar at the minimum width"));
    }

    void widthsAreRestored()
    {
        const QString file = m_config.filePath(QStringLiteral("restore"));
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            fixture.window->resize(1400, 700);
            QVERIFY(fixture.connectToServer());
            QTest::qWait(700);
            dragBy(fixture.window, QStringLiteral("resizeHandle_Sidebar"), 90);
            openPage(fixture.window, QStringLiteral("HomePage"));
            openAlbumPage(fixture.window);
            dragBy(fixture.window, QStringLiteral("resizeHandle_PageHomePage"), 70);
            QVERIFY(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")) > 0);
            QVERIFY(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("PageHomePage")) > 0);
        }
        UiFixture fixture(file);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QTest::qWait(700);
        QCOMPARE(width(sidebar(fixture.window)), invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("Sidebar")));
        openPage(fixture.window, QStringLiteral("HomePage"));
        openAlbumPage(fixture.window);
        QQuickItem *handle = find(fixture.window->contentItem(), QStringLiteral("resizeHandle_PageHomePage"));
        QVERIFY(handle);
        QCOMPARE(width(handle->parentItem()), invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("PageHomePage")));
    }

    void pageDividerResizes()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("pages")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        openPage(window, QStringLiteral("HomePage"));
        const QString name = QStringLiteral("resizeHandle_PageHomePage");
        // One page fills the row, so it has no divider.
        QVERIFY(!find(window->contentItem(), name));
        openAlbumPage(window);
        QQuickItem *handle = find(window->contentItem(), name);
        QVERIFY(handle);
        QCOMPARE(handle->childItems().last()->cursor().shape(), Qt::SplitHCursor);
        QQuickItem *home = handle->parentItem();
        QQuickItem *row = pageStack(window);
        const int column = qRound(row->property("defaultColumnWidth").toDouble());
        const int minimum = qRound(handle->property("minimumWidth").toDouble());
        const int maximum = qRound(handle->property("maximumWidth").toDouble());
        QCOMPARE(maximum, qRound(row->width()) - column);
        QVERIFY(minimum < column);
        QCOMPARE(width(home), column);
        QQuickItem *album = row->property("currentItem").value<QQuickItem *>();
        QVERIFY(album && album != home);
        QCOMPARE(qRound(album->x()), qRound(home->x() + home->width()));
        QCOMPARE(qRound(album->width()), qRound(row->width()) - column);

        // A drag changes the width of the first page. The last page keeps the rest of the row.
        dragBy(window, name, 80);
        QTRY_COMPARE(width(home), column + 80);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("PageHomePage")), column + 80);
        QCOMPARE(qRound(album->width()), qRound(row->width()) - column - 80);
        QVERIFY(stable(window, QStringLiteral("page drag")));

        dragTo(window, name, window->width() - 1);
        QTRY_COMPARE(width(home), maximum);
        QCOMPARE(qRound(album->width()), column);
        QVERIFY(stable(window, QStringLiteral("page maximum")));
        checkFit(window, QStringLiteral("page maximum"));
        dragTo(window, name, 1);
        QTRY_COMPARE(width(home), minimum);
        QVERIFY(stable(window, QStringLiteral("page minimum")));
        checkFit(window, QStringLiteral("page minimum"));

        // The keys change the width. The right key makes the page wider.
        handle = find(window->contentItem(), name);
        handle->forceActiveFocus();
        QVERIFY(handle->hasActiveFocus());
        const int step = handle->property("keyStep").toInt();
        QTest::keyClick(window, Qt::Key_Right);
        QTRY_COMPARE(width(home), minimum + step);
        QTest::keyClick(window, Qt::Key_Left);
        QTRY_COMPARE(width(home), minimum);

        // The window shrinks: the page follows the limit, and it returns to the chosen width when the window grows.
        dragBy(window, name, 100);
        QTRY_COMPARE(width(home), minimum + 100);
        window->resize(900, 700);
        QVERIFY(stable(window, QStringLiteral("page shrink")));
        QVERIFY(width(home) <= qRound(row->width()) - column);
        checkFit(window, QStringLiteral("page shrink"));
        window->resize(1400, 700);
        QVERIFY(stable(window, QStringLiteral("page grow")));
        QCOMPARE(width(home), minimum + 100);

        // A double click sets the default width again.
        doubleClick(window, name);
        QTRY_COMPARE(width(home), column);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("PageHomePage")), 0);

        // A window that is too narrow for two columns shows one page, without a divider.
        window->resize(window->minimumWidth(), 700);
        QTest::qWait(700);
        QVERIFY(!find(window->contentItem(), name));
        checkFit(window, QStringLiteral("page at the minimum width"));
    }

    /// Every page, with a second page next to it, at three window widths. Each divider goes to its largest and smallest
    /// width.
    void everyPageFitsAtTheLimitsOfTheDividers()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("limits")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        QVERIFY(fixture.connectToServer());
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        const QStringList pages{QStringLiteral("HomePage"),
                                QStringLiteral("AlbumsPage"),
                                QStringLiteral("ArtistsPage"),
                                QStringLiteral("SongsPage"),
                                QStringLiteral("GenresPage"),
                                QStringLiteral("PlaylistsPage"),
                                QStringLiteral("FavoritesPage"),
                                QStringLiteral("HistoryPage"),
                                QStringLiteral("StatsPage"),
                                QStringLiteral("GroupPage"),
                                QStringLiteral("BookmarksPage"),
                                QStringLiteral("RadioPage")};
        const QStringList handles{QStringLiteral("resizeHandle_Sidebar"), QStringLiteral("panelResizeHandle")};
        for (const int windowWidth : {window->minimumWidth(), 800, 1400}) {
            window->resize(windowWidth, 700);
            for (const QString &page : pages) {
                openPage(window, page);
                openAlbumPage(window);
                const QString pageHandle = QStringLiteral("resizeHandle_Page") + page;
                checkFit(window, QStringLiteral("%1 %2 default").arg(page).arg(windowWidth));
                for (const bool large : {true, false}) {
                    // The sidebar, the panel, and the page, in turn, to the end of the window or to the other end.
                    for (const QString &handle : QStringList{handles.at(0), handles.at(1), pageHandle}) {
                        if (find(window->contentItem(), handle)) {
                            dragTo(window, handle, large ? window->width() - 1 : 1);
                        }
                    }
                    checkFit(window, QStringLiteral("%1 %2 %3").arg(page).arg(windowWidth).arg(large ? QStringLiteral("large") : QStringLiteral("small")));
                }
                for (const QString &handle : QStringList{handles.at(0), handles.at(1), pageHandle}) {
                    if (find(window->contentItem(), handle)) {
                        doubleClick(window, handle);
                    }
                }
            }
        }
    }

    void settingsWindowFitsAndItsSidebarResizes()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("settings")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openSettings", Q_ARG(QString, QString())));
        auto *settings = fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        QTRY_VERIFY(settings->isVisible());
        const QString name = QStringLiteral("resizeHandle_SettingsSidebar");
        QTest::qWait(700);
        QObject *drawer = sidebar(settings);
        const int standard = width(drawer);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SettingsSidebar")), 0);

        dragBy(settings, name, 40);
        QTRY_COMPARE(width(drawer), standard + 40);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SettingsSidebar")), standard + 40);
        doubleClick(settings, name);
        QTRY_COMPARE(width(drawer), standard);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SettingsSidebar")), 0);

        const QStringList categories{QStringLiteral("general"),
                                     QStringLiteral("playback"),
                                     QStringLiteral("audio"),
                                     QStringLiteral("library"),
                                     QStringLiteral("offline"),
                                     QStringLiteral("visualiser"),
                                     QStringLiteral("discord"),
                                     QStringLiteral("shortcuts"),
                                     QStringLiteral("server")};
        for (const QSize size : {QSize(settings->minimumWidth(), settings->minimumHeight()), QSize(1000, 700)}) {
            settings->resize(size);
            for (const QString &category : categories) {
                QVERIFY(QMetaObject::invokeMethod(settings, "openCategory", Q_ARG(QString, category)));
                QTest::qWait(300);
                for (const bool large : {true, false}) {
                    dragTo(settings, name, large ? settings->width() - 1 : 1);
                    checkFit(settings, QStringLiteral("settings %1 %2x%3 %4").arg(category).arg(size.width()).arg(size.height()).arg(large ? QStringLiteral("large") : QStringLiteral("small")));
                }
                doubleClick(settings, name);
            }
        }
    }

    void miniPlayerAndDialogsFitTheMinimumSize()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("small")));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;
        window->resize(window->minimumWidth(), window->minimumHeight());
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") > 300, 15'000);

        auto *mini = window->findChild<QQuickWindow *>(QStringLiteral("miniPlayerWindow"));
        QVERIFY(mini);
        QVERIFY(QMetaObject::invokeMethod(window, "toggleMiniPlayer"));
        QTRY_VERIFY(mini->isVisible());
        for (const int miniWidth : {mini->minimumWidth(), mini->maximumWidth()}) {
            mini->resize(miniWidth, mini->height());
            checkFit(mini, QStringLiteral("mini player %1").arg(miniWidth));
        }
        QVERIFY(QMetaObject::invokeMethod(window, "toggleMiniPlayer"));

        // The dialogs of the main window, at the smallest size of the window.
        const QList<QPair<QString, QString>> dialogs{{QStringLiteral("offlineFolderDialog"), QStringLiteral("open")},
                                                     {QStringLiteral("sleepTimerDialog"), QStringLiteral("openDialog")},
                                                     {QStringLiteral("bookmarkDialog"), QStringLiteral("openDialog")},
                                                     {QStringLiteral("quitDialog"), QStringLiteral("open")}};
        for (const auto &[dialogName, method] : dialogs) {
            auto *dialog = window->findChild<QObject *>(dialogName);
            if (!dialog) {
                continue;
            }
            QVERIFY(QMetaObject::invokeMethod(dialog, method.toLatin1().constData()));
            QTest::qWait(300);
            checkFit(window, dialogName);
            QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
            QTest::qWait(300);
        }
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiDividers test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uidividers.moc"
