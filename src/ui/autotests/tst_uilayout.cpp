// SPDX-License-Identifier: GPL-3.0-or-later
#include "layoutcheck.h"
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QFile>
#include <QIcon>
#include <QQmlContext>
#include <QQmlProperty>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::EnumArg;
using Testing::child;
using Testing::invoke;
using Testing::invokeEnum;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;

/// Opens every page at different window widths, with the sidebar and the side panel open. No visible item may reach
/// beyond the window. With ARAEPLAY_SHOT_DIR set, the test also saves an image of each page.
class TestUiLayout : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    void check(QQuickWindow *window, const QString &name)
    {
        QTest::qWait(700);
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
        const QStringList clipped = LayoutCheck::clippedItems(window->contentItem(), QRectF(0, 0, window->width(), window->height()));
        QVERIFY2(clipped.isEmpty(), qPrintable(name + QLatin1Char('\n') + clipped.join(QLatin1Char('\n'))));
    }

    static QQuickItem *itemNamed(QQuickItem *root, const QString &name)
    {
        QQuickItem *hidden = nullptr;
        const auto children = root->childItems();
        for (QQuickItem *child : children) {
            if (child->objectName() == name) {
                if (child->isVisible()) {
                    return child;
                }
                hidden = hidden ? hidden : child;
            }
            if (QQuickItem *found = itemNamed(child, name)) {
                if (found->isVisible()) {
                    return found;
                }
                hidden = hidden ? hidden : found;
            }
        }
        return hidden;
    }

    /// Make a server with song files, pin an album, and wait until all files are ready.
    static bool prepareOffline(UiFixture &fixture)
    {
        fixture.server.serveSongFiles = true;
#if ARAEPLAY_UI_RUST
        Testing::offline_test_free_bytes(100LL * 1024 * 1024 * 1024);
#else
        fixture.cppOnlyOffline().downloader()->setFreeSpaceFunction([](const QString &) {
            return 100LL * 1024 * 1024 * 1024;
        });
#endif
        return fixture.load() && fixture.connectToServer() && fixture.activate();
    }

#if ARAEPLAY_UI_RUST
    using OfflineKind = OfflineControllerEnums::Kind;
    using OfflineItemState = OfflineControllerEnums::ItemState;
    static constexpr OfflineKind kOfflineAlbum = OfflineControllerEnums::Album;
    static constexpr OfflineKind kOfflinePlaylist = OfflineControllerEnums::Playlist;
    static constexpr OfflineItemState kOfflineReady = OfflineControllerEnums::Ready;
#else
    using OfflineKind = OfflineController::Kind;
    using OfflineItemState = OfflineController::ItemState;
    static constexpr OfflineKind kOfflineAlbum = OfflineController::Album;
    static constexpr OfflineKind kOfflinePlaylist = OfflineController::Playlist;
    static constexpr OfflineItemState kOfflineReady = OfflineController::Ready;
#endif

    static bool pinAndWait(UiFixture &fixture, OfflineKind kind, const QString &id)
    {
        QObject *controller = fixture.offlineControllerObject();
        if (!prop<bool>(controller, "storageChosen")) {
            invoke(controller, "confirmFolder", fixture.data.filePath(QStringLiteral("offline-files")));
            if (!QTest::qWaitFor([controller]() { return prop<bool>(controller, "storageChosen"); }, 5'000)) {
                return false;
            }
        }
        invoke(controller, "setPinned", EnumArg{offlineKindTypeName, kind}, id, id, true);
        return QTest::qWaitFor(
            [controller, kind, id]() {
                const auto state = invokeEnum<OfflineItemState>(controller, kind == kOfflineAlbum ? "albumState" : "playlistState", id);
                return invokeR<bool>(controller, "isPinned", EnumArg{offlineKindTypeName, kind}, id) && prop<int>(controller, "waitingCount") == 0 && state == kOfflineReady;
            },
            30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(qEnvironmentVariable("ARAEPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    void pagesFitTheWindow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        // The setup page, before the window has a server.
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            check(window, QStringLiteral("layout-SetupPage-%1").arg(width));
        }

        QVERIFY(fixture.connectToServer());
        fixture.server.radioStations.append({QStringLiteral("r1"),
                                             QStringLiteral("Long Radio Station Name For Layout Check"),
                                             QStringLiteral("https://radio.example.com/very/long/stream/path"),
                                             QStringLiteral("https://radio.example.com/home"),
                                             {}});
        invoke(fixture.radioStationsObject(), "refresh");
        QTRY_VERIFY_WITH_TIMEOUT(prop<int>(fixture.radioStationsObject(), "count") == 1, 15'000);
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") > 600, 15'000);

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
        const QList<int> widths{window->minimumWidth(), 800, 1400};
        // An empty name stands for a closed side panel.
        const QStringList modules = qEnvironmentVariable("ARAEPLAY_LAYOUT_MODULES", QStringLiteral("none,queue,nowplaying,equalizer,group")).split(QLatin1Char(','));
        for (const QString &module : modules) {
            setProp(fixture.settingsObject(), "sidePanelModule", module == QLatin1String("none") ? QString() : module);
            setProp(fixture.settingsObject(), "sidePanelVisible", module != QLatin1String("none"));
            for (const int width : widths) {
                window->resize(width, 700);
                for (const QString &page : pages) {
                    QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
                    check(window, QStringLiteral("layout-%1-%2-%3").arg(module, page).arg(width));
                }
            }
        }
    }

    /// The buttons "Back" and "Home" stand before the search field. With the button of the downloads shown, no two controls of the
    /// header overlap at any width, and the search field keeps its minimum width.
    void theHeaderFitsTheMinimumWidth()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("headerhistory")));
        QVERIFY(prepareOffline(fixture));
        QQuickWindow *window = fixture.window;
        QVERIFY(pinAndWait(fixture, kOfflineAlbum, QStringLiteral("al0-0")));
        const QStringList names{QStringLiteral("backButton"),
                                QStringLiteral("homeButton"),
                                QStringLiteral("searchField"),
                                QStringLiteral("offlineButton"),
                                QStringLiteral("miniPlayerButton"),
                                QStringLiteral("settingsButton")};
        QList<QQuickItem *> items;
        for (const QString &name : names) {
            QQuickItem *item = itemNamed(window->contentItem(), name);
            QVERIFY2(item, qPrintable(name));
            items.append(item);
        }
        QTRY_VERIFY(items.at(3)->isVisible());
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            QTest::qWait(300);
            QRectF previous;
            for (int index = 0; index < items.size(); ++index) {
                QQuickItem *item = items.at(index);
                QVERIFY2(item->isVisible(), qPrintable(names.at(index)));
                const QRectF rect = item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
                QVERIFY2(rect.width() > 0 && rect.height() > 0, qPrintable(names.at(index)));
                if (index > 0) {
                    QVERIFY2(rect.left() >= previous.right() - 0.5,
                             qPrintable(QStringLiteral("%1 overlaps the control before it at width %2").arg(names.at(index)).arg(width)));
                }
                QVERIFY2(rect.right() <= window->width() + 0.5, qPrintable(names.at(index)));
                previous = rect;
            }
            const qreal minimumSearchWidth = QQmlProperty(items.at(2), QStringLiteral("Layout.minimumWidth"), qmlContext(items.at(2))).read().toReal();
            QVERIFY(minimumSearchWidth > 0);
            QVERIFY(items.at(2)->width() >= minimumSearchWidth - 0.5);
            check(window, QStringLiteral("layout-header-history-%1").arg(width));
        }
    }

    /// The popup of the downloads, with a ready pin and then with a download that runs.
    void theOfflinePopupFitsTheWindow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("offlinepopup")));
        QVERIFY(prepareOffline(fixture));
        QQuickWindow *window = fixture.window;
        QVERIFY(pinAndWait(fixture, kOfflineAlbum, QStringLiteral("al0-0")));
        QVERIFY(pinAndWait(fixture, kOfflinePlaylist, QStringLiteral("p1")));

        QQuickItem *button = itemNamed(window->contentItem(), QStringLiteral("offlineButton"));
        QVERIFY(button);
        QTRY_VERIFY(button->isVisible());
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
            QTRY_VERIFY(popup->property("visible").toBool());
            QTRY_VERIFY(itemNamed(window->contentItem(), QStringLiteral("offlinePinRow")) != nullptr);
            check(window, QStringLiteral("layout-offline-popup-%1").arg(width));
            QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
            QTRY_VERIFY(!popup->property("visible").toBool());
        }

        // A download runs: the popup shows the label and the bar of the run.
        fixture.server.latencyMs = 1'000;
        invoke(fixture.offlineControllerObject(), "setPinned", EnumArg{offlineKindTypeName, kOfflineAlbum}, QStringLiteral("al0-1"), QStringLiteral("al0-1"), true);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.offlineControllerObject(), "downloading"), 30'000);
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
            QTRY_VERIFY(popup->property("visible").toBool());
            QTRY_VERIFY(itemNamed(window->contentItem(), QStringLiteral("offlineRunLabel")) != nullptr);
            check(window, QStringLiteral("layout-offline-popup-run-%1").arg(width));
            QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
            QTRY_VERIFY(!popup->property("visible").toBool());
        }
        fixture.server.latencyMs = 0;
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(fixture.offlineControllerObject(), "waitingCount"), 0, 60'000);
    }

    /// The dialog of the first folder choice, also with the message about a folder that cannot be used.
    void theOfflineFolderDialogFitsTheWindow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("offlinefolder")));
        QVERIFY(prepareOffline(fixture));
        QQuickWindow *window = fixture.window;
        auto *dialog = window->findChild<QObject *>(QStringLiteral("offlineFolderDialog"));
        QVERIFY(dialog);
        // A path of a file is not a folder, so the dialog shows its message.
        const QString file = fixture.data.filePath(QStringLiteral("not-a-folder"));
        QFile marker(file);
        QVERIFY(marker.open(QIODevice::WriteOnly));
        marker.close();
        for (const bool withProblem : {false, true}) {
            for (const int width : {window->minimumWidth(), 800, 1400}) {
                window->resize(width, 700);
                QVERIFY(QMetaObject::invokeMethod(dialog, "open"));
                // The dialog sets its folder when it is open, so the test waits for that first.
                QTRY_VERIFY(dialog->property("opened").toBool());
                if (withProblem) {
                    dialog->setProperty("directory", file);
                    QTRY_VERIFY(itemNamed(window->contentItem(), QStringLiteral("offlineFolderProblem")) && itemNamed(window->contentItem(), QStringLiteral("offlineFolderProblem"))->isVisible());
                }
                check(window, QStringLiteral("layout-offline-folder%1-%2").arg(withProblem ? QStringLiteral("-problem") : QString()).arg(width));
                QVERIFY(QMetaObject::invokeMethod(dialog, "close"));
                QTRY_VERIFY(!dialog->property("visible").toBool());
            }
        }
    }

    /// The offline bar with a short text, and with the text of a waiting change.
    void theOfflineBarFitsTheWindow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("offlinebar")));
        QVERIFY(prepareOffline(fixture));
        QQuickWindow *window = fixture.window;
        QQuickItem *bar = itemNamed(window->contentItem(), QStringLiteral("offlineBar"));
        QVERIFY(bar);
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        QTRY_VERIFY(bar->isVisible());
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            check(window, QStringLiteral("layout-offline-bar-%1").arg(width));
        }

        Song song;
        song.id = QStringLiteral("s0-0-1");
        song.title = QStringLiteral("First");
        invoke(fixture.annotationsObject(), "setStarred", QVariant::fromValue(song), true);
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(child(fixture.sessionObject(), "writeQueue"), "pendingCount"), 1, 15'000);
        QTRY_VERIFY(bar->property("text").toString().contains(QStringLiteral("waits")));
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            check(window, QStringLiteral("layout-offline-bar-writes-%1").arg(width));
        }

        // The pages stay inside the window with the bar, too.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        window->resize(window->minimumWidth(), 700);
        check(window, QStringLiteral("layout-offline-bar-AlbumsPage-%1").arg(window->minimumWidth()));
    }

    /// The category "Offline" of the settings window.
    void theOfflineSettingsFitTheWindow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("offlinesettings")));
        QVERIFY(prepareOffline(fixture));
        QVERIFY(pinAndWait(fixture, kOfflineAlbum, QStringLiteral("al0-0")));
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openSettings", Q_ARG(QString, QStringLiteral("offline"))));
        auto *settings = fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        QTRY_VERIFY_WITH_TIMEOUT(itemNamed(settings->contentItem(), QStringLiteral("workOfflineBox")) != nullptr, 10'000);
        for (const int width : {settings->minimumWidth(), 800, 1400}) {
            settings->resize(width, 700);
            check(settings, QStringLiteral("layout-offline-settings-%1").arg(width));
        }
        // The page in the manual offline mode.
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        for (const int width : {settings->minimumWidth(), 1400}) {
            settings->resize(width, 700);
            check(settings, QStringLiteral("layout-offline-settings-offline-%1").arg(width));
        }
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiLayout test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uilayout.moc"
