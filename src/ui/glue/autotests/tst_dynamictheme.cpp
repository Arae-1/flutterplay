// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of DynamicTheme with the fake server and temporary cover files.
#include "core/library/coverartcache.h"
#include "core/player/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/dynamictheme.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QApplication>
#include <QBuffer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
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

/// Write a solid colour image into the cover cache for one key.
void writeCachedCover(Session &session, const QString &key, const QColor &colour)
{
    CoverArtCache *cache = session.coverArtCache();
    QVERIFY(cache);
    const QString path = cache->cachePath(key, 128);
    QVERIFY(QDir().mkpath(QFileInfo(path).path()));
    QImage image(64, 64, QImage::Format_ARGB32);
    image.fill(colour);
    QVERIFY(image.save(path, "PNG"));
}
} // namespace

class TestDynamicTheme : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;
    int m_configCounter = 0;

    struct Fixture {
        Fixture(TestDynamicTheme *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , settings(KSharedConfig::openConfig(test->m_config.filePath(QStringLiteral("rc%1").arg(++test->m_configCounter)), KConfig::SimpleConfig))
        {
            server.streamData = test->m_wav;
            server.songsShareAlbumCover = true;
            server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(200, 50, 40)));
            server.coverImages.insert(QStringLiteral("al-al0-1"), pngOf(QColor(40, 90, 200)));
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
            theme = std::make_unique<DynamicTheme>(&session, playback.controller(), &settings);
        }

        PlaybackController *controller()
        {
            return playback.controller();
        }

        Session session;
        Playback playback;
        AppSettings settings;
        std::unique_ptr<DynamicTheme> theme;
    };

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
        QVERIFY(m_audio.isValid());
        QVERIFY(m_config.isValid());

        const QString wavPath = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(wavPath, 30));
        QFile file(wavPath);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void defaultStateIsInactive()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f(this, server);

        QVERIFY(!f.settings.dynamicTheme());
        QVERIFY(!f.theme->active());
        QVERIFY(!f.theme->scheme());
        QCOMPARE(f.theme->calculations(), 0);
        QVERIFY(!qApp->property("KDE_COLOR_SCHEME_PATH").isValid());
    }

    void activatesWithCoverAndSwitchesSchemes()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f(this, server);

        f.settings.setDynamicTheme(true);
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(f.controller()->hasSong());

        QTRY_VERIFY(f.theme->active());
        QVERIFY(f.theme->scheme());
        QCOMPARE(f.theme->calculations(), 1);
        // The application gets a scheme file and a palette.
        const QString path = qApp->property("KDE_COLOR_SCHEME_PATH").toString();
        QVERIFY(QFileInfo::exists(path));

        // Light and dark schemes differ in window lightness.
        f.theme->setSchemeOverride(false);
        const QColor lightWindow = QColor::fromRgb(f.theme->scheme()->window.background);
        QVERIFY(lightWindow.lightness() > 128);
        QCOMPARE(QApplication::palette().color(QPalette::Window), lightWindow);

        QSignalSpy changedSpy(f.theme.get(), &DynamicTheme::changed);
        f.theme->setSchemeOverride(true);
        QCOMPARE(changedSpy.count(), 1);
        const QColor darkWindow = QColor::fromRgb(f.theme->scheme()->window.background);
        QVERIFY(darkWindow.lightness() < 128);
        QVERIFY(lightWindow != darkWindow);
        QCOMPARE(QApplication::palette().color(QPalette::Window), darkWindow);
        QVERIFY(qApp->property("KDE_COLOR_SCHEME_PATH").toString() != path);
    }

    void cachesPalettesByCoverKey()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f(this, server);

        f.settings.setDynamicTheme(true);
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(f.theme->active());
        QCOMPARE(f.theme->calculations(), 1);
        const QRgb firstHighlight = f.theme->scheme()->selection.background;

        // Another album has a different cover key: calculates a second palette.
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-1")}}, 0);
        QTRY_COMPARE(f.theme->calculations(), 2);
        QTRY_VERIFY(f.theme->scheme()->selection.background != firstHighlight);

        // Playing the first album again uses the cached palette without a new calculation.
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE(f.theme->scheme()->selection.background, firstHighlight);
        QCOMPARE(f.theme->calculations(), 2);
    }

    void aCoverFileOfTheCacheCostsNoRequest()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f(this, server);

        writeCachedCover(f.session, QStringLiteral("al-al0-1"), QColor(40, 200, 90));
        f.settings.setDynamicTheme(true);
        const int requests = server.hits(QStringLiteral("/rest/getCoverArt"));
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-1")}}, 0);
        QTRY_VERIFY(f.theme->active());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), requests);
    }

    void aGreyOrBrokenCoverGivesNoColours()
    {
        FakeNavidrome server(1, 2, 1);
        QVERIFY(server.start());
        Fixture f(this, server);

        server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(128, 128, 128)));
        f.settings.setDynamicTheme(true);
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE(f.theme->calculations(), 1);
        QTest::qWait(200);
        QVERIFY(!f.theme->active());
        QVERIFY(!qApp->property("KDE_COLOR_SCHEME_PATH").isValid());

        server.coverImages.insert(QStringLiteral("al-al0-1"), QByteArray("not an image"));
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-1")}}, 0);
        QTRY_COMPARE(f.theme->calculations(), 2);
        QTest::qWait(200);
        QVERIFY(!f.theme->active());
    }

    void deactivatesWhenDisabledOrStopped()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        Fixture f(this, server);

        const QPalette systemPalette = QApplication::palette();
        f.settings.setDynamicTheme(true);
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(f.theme->active());

        // Disabling the setting deactivates the theme.
        f.settings.setDynamicTheme(false);
        QVERIFY(!f.theme->active());
        QVERIFY(!qApp->property("KDE_COLOR_SCHEME_PATH").isValid());
        QCOMPARE(QApplication::palette(), systemPalette);

        // Re-enabling uses the cached palette and activates again.
        f.settings.setDynamicTheme(true);
        QVERIFY(f.theme->active());

        // Clearing the queue leaves no current song and deactivates the theme.
        f.controller()->queue()->clear();
        QTRY_VERIFY(!f.controller()->hasSong());
        QVERIFY(!f.theme->active());
        QVERIFY(!qApp->property("KDE_COLOR_SCHEME_PATH").isValid());
    }
};

int main(int argc, char *argv[])
{
    QApplication app(argc, argv);
    TestDynamicTheme test;
    return QTest::qExec(&test, argc, argv);
}
#include "tst_dynamictheme.moc"
