// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/session.h"
#include "ui/qmltypes.h"

#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

/// Loads the real QML of the application with a fake server and grabs an image of each page.
class TestUiRender : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    MemoryCredentialStore m_credentials;

    /// The number of different colours in a sparse sample of the image. A page that did not draw has very few.
    static int colourCount(const QImage &image)
    {
        QSet<QRgb> colours;
        for (int y = 0; y < image.height(); y += 3) {
            for (int x = 0; x < image.width(); x += 3) {
                colours.insert(image.pixel(x, y));
            }
        }
        return int(colours.size());
    }

    static QImage grab(QQuickWindow *window)
    {
        // Wait for the images, the models, and the animations of the page.
        QTest::qWait(700);
        return window->grabWindow();
    }

    static void save(const QImage &image, const QString &name)
    {
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(image.save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    void checkPage(QQuickWindow *window, const QString &name)
    {
        const QImage image = grab(window);
        QVERIFY2(!image.isNull(), qPrintable(name));
        QCOMPARE(image.size(), window->size() * window->devicePixelRatio());
        QVERIFY2(colourCount(image) > 40, qPrintable(name));
        save(image, name);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void rendersEveryPage()
    {
        FakeNavidrome server(6, 3, 5);
        QVERIFY(server.start());

        Session session(m_data.path(), m_cache.path(), &m_credentials);
        SessionForeign::instance = &session;

        QQmlApplicationEngine engine;
        engine.addImageProvider(QStringLiteral("cover"), new CoverArtImageProvider(&session));
        KLocalization::setupLocalizedContext(&engine);
        engine.loadFromModule("local.arae.araeplay.app", "Main");
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
        QVERIFY(window);
        qInfo() << "graphics API" << window->rendererInterface()->graphicsApi();
        session.start();

        checkPage(window, QStringLiteral("setup"));

        session.connectToServer(QStringLiteral("Home"), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);

        const QStringList pages{QStringLiteral("AlbumsPage"),
                                QStringLiteral("ArtistsPage"),
                                QStringLiteral("SongsPage"),
                                QStringLiteral("GenresPage"),
                                QStringLiteral("PlaylistsPage"),
                                QStringLiteral("FavoritesPage"),
                                QStringLiteral("ServerPage")};
        for (const QString &page : pages) {
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            checkPage(window, page);
        }

        const QVariantMap albumProperties{{QStringLiteral("albumId"), QStringLiteral("al0-0")}, {QStringLiteral("title"), QStringLiteral("One album")}};
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, albumProperties)));
        checkPage(window, QStringLiteral("AlbumSongs"));

        // The pointer over a row of a list.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));
        QTest::qWait(700);
        QTest::mouseMove(window, QPoint(600, 150));
        checkPage(window, QStringLiteral("ArtistsHover"));

        // A sync that fails shows an error message above the bars.
        server.failingEndpoint = QStringLiteral("getArtists");
        session.refresh(true);
        QTRY_VERIFY_WITH_TIMEOUT(!session.syncError().isEmpty(), 15'000);
        checkPage(window, QStringLiteral("SyncError"));

        window->setProperty("sidebarOpen", false);
        checkPage(window, QStringLiteral("SidebarClosed"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    QQuickStyle::setStyle(QStringLiteral("AeroStyle"));
    // The offscreen platform uses the software backend. A developer can select a GPU backend (for example
    // "vulkan" with a software driver) to check the pages that need shader effects.
    const QString api = qEnvironmentVariable("ARAEPLAY_SHOT_API");
    if (api == QLatin1String("vulkan")) {
        QQuickWindow::setGraphicsApi(QSGRendererInterface::Vulkan);
    } else if (api == QLatin1String("opengl")) {
        QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);
    }
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiRender test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uirender.moc"
