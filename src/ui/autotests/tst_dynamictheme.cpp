// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_dynamictheme.cpp to the Rust QObject DynamicTheme (crate flutterplay_desktop, module
// dynamic_theme). The core runs on the fake Navidrome server, as in the application. The case names are the names of
// tst_dynamictheme.cpp.
//
// The setting "dynamicTheme" is the C++ AppSettings (it exists in both builds). The test connects it to the Rust object as the
// application does (main.cpp). The covers of the cache are written to the place that the core reads (cover_cache_path).
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/dynamic_theme.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QApplication>
#include <QBuffer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPalette>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
constexpr const char *kSchemePath = "KDE_COLOR_SCHEME_PATH";
const QString kCoverRoute = QStringLiteral("/rest/getCoverArt");

QByteArray pngOf(const QColor &colour)
{
    QImage image(64, 64, QImage::Format_ARGB32);
    image.fill(colour);
    QByteArray bytes;
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::WriteOnly);
    image.save(&buffer, "PNG");
    return bytes;
}

/// The text of a Rust string argument.
::rust::Str rustText(const QByteArray &text)
{
    return ::rust::Str(text.constData(), static_cast<size_t>(text.size()));
}

/// Write a solid colour image into the cover cache of the core, for one key (the file that the core finds without a request).
void writeCachedCover(const QString &key, const QColor &colour)
{
    const QByteArray id = key.toUtf8();
    const ::rust::String rawPath = cover_cache_path(rustText(id), 128);
    const QString path = QString::fromUtf8(rawPath.data(), static_cast<qsizetype>(rawPath.size()));
    QVERIFY(!path.isEmpty());
    QVERIFY(QDir().mkpath(QFileInfo(path).path()));
    QImage image(64, 64, QImage::Format_ARGB32);
    image.fill(colour);
    QVERIFY(image.save(path, "PNG"));
}
} // namespace

class TestDynamicThemeRs : public QObject
{
    Q_OBJECT

private:
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    int m_configCounter = 0;

    /// The objects of one case. Each case has its own folders, so a saved queue or a library of an earlier case is not read.
    struct Fixture {
        QTemporaryDir data;
        QTemporaryDir cache;
        QTemporaryDir config;
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::AppSettings> settings;
        std::unique_ptr<Rust::DynamicTheme> theme;
    };

    /// Make the objects, wait until the backend is ready and its first sync has filled the library cache. The settings and the theme
    /// are connected as the application connects them.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        QVERIFY(f.data.isValid());
        QVERIFY(f.cache.isValid());
        QVERIFY(f.config.isValid());
        server.songsShareAlbumCover = true;
        server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(200, 50, 40)));
        server.coverImages.insert(QStringLiteral("al-al0-1"), pngOf(QColor(40, 90, 200)));
        const std::string data = f.data.path().toStdString();
        const std::string cache = f.cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        const QString configFile = f.config.filePath(QStringLiteral("rc%1").arg(++m_configCounter));
        f.settings = std::make_unique<Rust::AppSettings>();
        f.settings->setConfigPath(configFile);
        f.settings->load();
        f.settings->bindCore();
        f.theme = std::make_unique<Rust::DynamicTheme>();
        f.theme->setDynamicThemeOption(f.settings->dynamicThemeValue());
        Rust::AppSettings *settings = f.settings.get();
        Rust::DynamicTheme *theme = f.theme.get();
        QObject::connect(settings, &Rust::AppSettings::dynamicThemeChanged, theme, [theme, settings]() {
            theme->setDynamicThemeOption(settings->dynamicThemeValue());
        });
        // The theme takes its cover from the controller, as the C++ theme does (its constructor takes the controller).
        Rust::PlaybackController *controller = f.playback->getController();
        theme->followController(controller);
        QObject::connect(controller, &Rust::PlaybackController::currentSongInfoChanged, theme, [theme, controller]() {
            theme->followController(controller);
        });
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
        // The first sync fills the library cache. A play of a song before that finds no song.
        QTRY_VERIFY_WITH_TIMEOUT(test_song_count() > 0, waitMs);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    /// Play an album of the fake server, from the song in the row.
    static void playAlbum(Fixture &f, const QString &albumId, int row)
    {
        f.playback->play({{QStringLiteral("albumId"), albumId}}, row);
    }

    static bool active(Fixture &f)
    {
        return f.theme->property("active").toBool();
    }

    static bool schemePathSet()
    {
        return qApp->property(kSchemePath).isValid();
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void defaultStateIsInactive()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        QVERIFY(!f.settings->dynamicThemeValue());
        QVERIFY(!active(f));
        QCOMPARE(f.theme->calculations(), 0);
        QVERIFY(!schemePathSet());
    }

    void activatesWithCoverAndSwitchesSchemes()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        f.settings->setDynamicTheme(true);
        playAlbum(f, QStringLiteral("al0-0"), 0);
        QTRY_VERIFY(controllerOf(f).property("hasSong").toBool());

        QTRY_VERIFY(active(f));
        QCOMPARE(f.theme->calculations(), 1);
        // The application gets a scheme file and a palette.
        const QString path = qApp->property(kSchemePath).toString();
        QVERIFY(QFileInfo::exists(path));

        // Light and dark schemes differ in window lightness.
        f.theme->setSchemeOverride(false);
        const QColor lightWindow = QColor::fromRgb(f.theme->windowBackground());
        QVERIFY(lightWindow.lightness() > 128);
        QCOMPARE(QApplication::palette().color(QPalette::Window), lightWindow);

        QSignalSpy changedSpy(f.theme.get(), &Rust::DynamicTheme::changed);
        f.theme->setSchemeOverride(true);
        QCOMPARE(changedSpy.count(), 1);
        const QColor darkWindow = QColor::fromRgb(f.theme->windowBackground());
        QVERIFY(darkWindow.lightness() < 128);
        QVERIFY(lightWindow != darkWindow);
        QCOMPARE(QApplication::palette().color(QPalette::Window), darkWindow);
        QVERIFY(qApp->property(kSchemePath).toString() != path);
    }

    void cachesPalettesByCoverKey()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        f.settings->setDynamicTheme(true);
        playAlbum(f, QStringLiteral("al0-0"), 0);
        QTRY_VERIFY(active(f));
        QCOMPARE(f.theme->calculations(), 1);
        const QRgb firstHighlight = f.theme->selectionBackground();

        // Another album has a different cover key: calculates a second palette.
        playAlbum(f, QStringLiteral("al0-1"), 0);
        QTRY_COMPARE(f.theme->calculations(), 2);
        QTRY_VERIFY(f.theme->selectionBackground() != firstHighlight);

        // Playing the first album again uses the cached palette without a new calculation.
        playAlbum(f, QStringLiteral("al0-0"), 0);
        QTRY_COMPARE(f.theme->selectionBackground(), firstHighlight);
        QCOMPARE(f.theme->calculations(), 2);
    }

    void aCoverFileOfTheCacheCostsNoRequest()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        writeCachedCover(QStringLiteral("al-al0-1"), QColor(40, 200, 90));
        f.settings->setDynamicTheme(true);
        const int requests = server.hits(kCoverRoute);
        playAlbum(f, QStringLiteral("al0-1"), 0);
        QTRY_VERIFY(active(f));
        QCOMPARE(server.hits(kCoverRoute), requests);
    }

    void aGreyOrBrokenCoverGivesNoColours()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(128, 128, 128)));
        f.settings->setDynamicTheme(true);
        playAlbum(f, QStringLiteral("al0-0"), 0);
        QTRY_COMPARE(f.theme->calculations(), 1);
        QTest::qWait(200);
        QVERIFY(!active(f));
        QVERIFY(!schemePathSet());

        server.coverImages.insert(QStringLiteral("al-al0-1"), QByteArray("not an image"));
        playAlbum(f, QStringLiteral("al0-1"), 0);
        QTRY_COMPARE(f.theme->calculations(), 2);
        QTest::qWait(200);
        QVERIFY(!active(f));
    }

    void deactivatesWhenDisabledOrStopped()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        const QPalette systemPalette = QApplication::palette();
        f.settings->setDynamicTheme(true);
        playAlbum(f, QStringLiteral("al0-0"), 0);
        QTRY_VERIFY(active(f));

        // Disabling the setting deactivates the theme.
        f.settings->setDynamicTheme(false);
        QVERIFY(!active(f));
        QVERIFY(!schemePathSet());
        QCOMPARE(QApplication::palette(), systemPalette);

        // Re-enabling uses the cached palette and activates again.
        f.settings->setDynamicTheme(true);
        QVERIFY(active(f));

        // Clearing the queue leaves no current song and deactivates the theme.
        f.playback->getQueue()->clear();
        QTRY_VERIFY(!controllerOf(f).property("hasSong").toBool());
        QVERIFY(!active(f));
        QVERIFY(!schemePathSet());
    }

    void theContractOfDynamicThemeStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/DynamicTheme.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "DynamicTheme.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::DynamicTheme::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    TestDynamicThemeRs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_dynamictheme.moc"
