// SPDX-License-Identifier: GPL-3.0-or-later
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

using namespace Araeplay;

/// Opens every page at different window widths, with the sidebar and the side panel open. No visible item may reach
/// beyond the window. With ARAEPLAY_SHOT_DIR set, the test also saves an image of each page.
class TestUiLayout : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    /// The visible items below an item that reach beyond the right edge of the window, or beyond the right edge of an
    /// item that clips them. An item that is wholly outside of such a clip rectangle (a delegate of a list that is far
    /// below the view) is not visible, so the check skips it. The result describes the items.
    static QStringList clippedItems(QQuickItem *item, QRectF clipRect)
    {
        QStringList result;
        if (!item->isVisible() || item->opacity() == 0) {
            return result;
        }
        const QRectF rect = item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
        if (item->width() > 0 && item->height() > 0) {
            if (!rect.intersects(clipRect)) {
                return result;
            }
            if (rect.right() > clipRect.right() + 1) {
                result << QStringLiteral("%1 %2 at %3,%4 size %5 right edge %6")
                              .arg(QString::fromLatin1(item->metaObject()->className()), item->objectName())
                              .arg(rect.x())
                              .arg(rect.y())
                              .arg(rect.width())
                              .arg(rect.right());
            }
        }
        // A view that scrolls sideways (the tabs of a narrow bar) shows its content in parts on purpose.
        if (item->property("contentWidth").toReal() > item->width() + 1) {
            return result;
        }
        if (item->clip()) {
            clipRect = clipRect.intersected(rect);
        }
        const auto children = item->childItems();
        for (QQuickItem *child : children) {
            result << clippedItems(child, clipRect);
        }
        return result;
    }

    void check(QQuickWindow *window, const QString &name)
    {
        QTest::qWait(700);
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
        const QStringList clipped = clippedItems(window->contentItem(), QRectF(0, 0, window->width(), window->height()));
        QVERIFY2(clipped.isEmpty(), qPrintable(name + QLatin1Char('\n') + clipped.join(QLatin1Char('\n'))));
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
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.playback.controller()->positionMs() > 600, 15'000);

        const QStringList pages{QStringLiteral("AlbumsPage"),
                                QStringLiteral("ArtistsPage"),
                                QStringLiteral("SongsPage"),
                                QStringLiteral("GenresPage"),
                                QStringLiteral("PlaylistsPage"),
                                QStringLiteral("FavoritesPage"),
                                QStringLiteral("GroupPage")};
        const QList<int> widths{window->minimumWidth(), 800, 1400};
        // An empty name stands for a closed side panel.
        const QStringList modules = qEnvironmentVariable("ARAEPLAY_LAYOUT_MODULES", QStringLiteral("none,queue,nowplaying,equalizer,group")).split(QLatin1Char(','));
        for (const QString &module : modules) {
            fixture.settings.setSidePanelModule(module == QLatin1String("none") ? QString() : module);
            fixture.settings.setSidePanelVisible(module != QLatin1String("none"));
            for (const int width : widths) {
                window->resize(width, 700);
                for (const QString &page : pages) {
                    QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
                    check(window, QStringLiteral("layout-%1-%2-%3").arg(module, page).arg(width));
                }
            }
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
