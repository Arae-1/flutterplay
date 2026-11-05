// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "core/player/clicktrack.h"
#include "ui/glue/coverartimageprovider.h"
#include "ui/glue/playback.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"
#include "ui/qmltypes.h"

#include <KIconTheme>
#include <KLocalizedQmlContext>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QFile>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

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

        // The songs of the fake server are a click track of 30 seconds. The audio output is the null output.
        QTemporaryDir audioDir;
        QVERIFY(audioDir.isValid());
        QVERIFY(writeClickTrack(audioDir.filePath(QStringLiteral("click.wav")), 30));
        QFile audioFile(audioDir.filePath(QStringLiteral("click.wav")));
        QVERIFY(audioFile.open(QIODevice::ReadOnly));
        server.streamData = audioFile.readAll();

        Session session(m_data.path(), m_cache.path(), &m_credentials);
        SessionForeign::instance = &session;
        Playback playback(&session);
        MpvPlayer::Options playerOptions;
        playerOptions.audioOutput = QStringLiteral("null");
        QVERIFY(playback.initialize(playerOptions));
        PlaybackForeign::instance = &playback;
        Search search(&session);
        SearchForeign::instance = &search;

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
                                QStringLiteral("QueuePage"),
                                QStringLiteral("ServerPage")};
        for (const QString &page : pages) {
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            checkPage(window, page);
        }

        const QVariantMap albumProperties{{QStringLiteral("albumId"), QStringLiteral("al0-0")}, {QStringLiteral("title"), QStringLiteral("One album")}};
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, albumProperties)));
        checkPage(window, QStringLiteral("AlbumSongs"));

        // A queue with a song that plays, and the queue page.
        playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(playback.controller()->positionMs() > 600, 15'000);
        checkPage(window, QStringLiteral("NowPlaying"));
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("QueuePage"))));
        checkPage(window, QStringLiteral("QueuePlaying"));
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        checkPage(window, QStringLiteral("SongsWithPlayingSong"));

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

        // A search from the field in the header opens the page with the results.
        server.failingEndpoint.clear();
        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("0001"))));
        QTRY_COMPARE_WITH_TIMEOUT(search.state(), Search::Done, 15'000);
        QCOMPARE(search.artists().size(), 1);
        QCOMPARE(window->property("currentPage").toString(), QStringLiteral("SearchPage"));
        checkPage(window, QStringLiteral("SearchResults"));

        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("no such music"))));
        QTRY_COMPARE_WITH_TIMEOUT(search.state(), Search::Done, 15'000);
        QVERIFY(search.songs().isEmpty());
        checkPage(window, QStringLiteral("SearchWithoutResults"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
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
