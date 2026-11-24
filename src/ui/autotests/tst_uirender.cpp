// SPDX-License-Identifier: GPL-3.0-or-later
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

/// Loads the real QML of the application with a fake server and grabs an image of each page.
class TestUiRender : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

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

    /// All items below an item.
    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    void checkPage(QQuickWindow *window, const QString &name)
    {
        const QImage image = grab(window);
        QVERIFY2(!image.isNull(), qPrintable(name));
        QCOMPARE(image.size(), window->size() * window->devicePixelRatio());
        QVERIFY2(colourCount(image) > 40, qPrintable(name));
        save(image, name);
    }

    /// The settings object of the ReplayGain part is a C++ only member: QML sets the properties one by one.
    static void cppOnlyResetReplayGain(UiFixture &fixture)
    {
#if ARAEPLAY_UI_RUST
        // The defaults of ReplayGainSettings: the mode Auto (3 in the Rust object), no preamp, no fallback gain.
        setProp(fixture.replayGainObject(), "mode", 3);
        setProp(fixture.replayGainObject(), "preampDb", 0.0);
        setProp(fixture.replayGainObject(), "fallbackDb", 0.0);
#else
        fixture.cppOnlyPlayback().replayGain()->setSettings({});
#endif
    }
    /// Play a list of songs from its first song. The C++ controller method is a C++ only member. The playback object has the same call for QML.
    static void playSongs(UiFixture &fixture, const QList<Song> &songs)
    {
#if ARAEPLAY_UI_RUST
        QVariantList values;
        for (const Song &song : songs) {
            values.append(QVariant::fromValue(song));
        }
        invoke(fixture.playbackObject(), "playSongList", values);
#else
        fixture.cppOnlyPlayback().controller()->playSongs(songs);
#endif
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(qEnvironmentVariable("ARAEPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    void rendersEveryPage()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        qInfo() << "graphics API" << window->rendererInterface()->graphicsApi();
        Testing::FakeNavidrome &server = fixture.server;
        QObject *session = fixture.sessionObject();
        QObject *queue = fixture.queueObject();
        QObject *search = fixture.searchObject();

        checkPage(window, QStringLiteral("setup"));

        QVERIFY(fixture.connectToServer());

        const QStringList pages{QStringLiteral("HomePage"),
                                QStringLiteral("AlbumsPage"),
                                QStringLiteral("ArtistsPage"),
                                QStringLiteral("SongsPage"),
                                QStringLiteral("GenresPage"),
                                QStringLiteral("PlaylistsPage"),
                                QStringLiteral("FavoritesPage"),
                                QStringLiteral("HistoryPage"),
                                QStringLiteral("StatsPage"),
                                QStringLiteral("BookmarksPage"),
                                QStringLiteral("RadioPage")};
        for (const QString &page : pages) {
            QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, page)));
            checkPage(window, page);
        }

        const QVariantMap albumProperties{{QStringLiteral("albumId"), QStringLiteral("al0-0")}, {QStringLiteral("title"), QStringLiteral("One album")}};
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QVERIFY(QMetaObject::invokeMethod(window, "pushPage", Q_ARG(QString, QStringLiteral("SongsPage")), Q_ARG(QVariant, albumProperties)));
        checkPage(window, QStringLiteral("AlbumSongs"));

        // A queue with a song that plays.
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_VERIFY_WITH_TIMEOUT(prop<qint64>(fixture.controllerObject(), "positionMs") > 600, 15'000);
        checkPage(window, QStringLiteral("NowPlaying"));
        // A medium window (no volume slider) and the narrowest window that the application allows (no album line, and the
        // seek bar in a row of its own). The bar must still show the song and the buttons.
        const QSize wideSize = window->size();
        window->resize(760, wideSize.height());
        checkPage(window, QStringLiteral("NowPlayingMedium"));
        window->resize(window->minimumWidth(), wideSize.height());
        checkPage(window, QStringLiteral("NowPlayingNarrow"));
        window->resize(wideSize);
        // A very long title scrolls in the box. The box and the buttons stay where they are.
        QQuickItem *barTitle = itemNamed(window, QStringLiteral("barTitle"));
        QVERIFY(barTitle);
        const QString shortTitle = barTitle->property("text").toString();
        QVERIFY(barTitle->setProperty("text", QStringLiteral("A very long title that does not fit in the box of the text")));
        checkPage(window, QStringLiteral("NowPlayingLongTitle"));
        window->resize(window->minimumWidth(), wideSize.height());
        checkPage(window, QStringLiteral("NowPlayingLongTitleNarrow"));
        window->resize(wideSize);
        QVERIFY(barTitle->setProperty("text", shortTitle));
        // The modes that are on, and the menu of the play modes.
        setProp(queue, "shuffle", true);
#if ARAEPLAY_UI_RUST
        setProp(queue, "repeat", static_cast<int>(PlayQueueModelEnums::RepeatOne));
        setProp(child(queue, "modes"), "stopAfterCurrent", true);
        checkPage(window, QStringLiteral("NowPlayingModesOn"));
        auto *modeButton = window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        QVERIFY(QMetaObject::invokeMethod(modeButton, "clicked"));
        checkPage(window, QStringLiteral("PlaybackModeMenu"));
        QTest::keyClick(window, Qt::Key_Escape);
        setProp(queue, "shuffle", false);
        setProp(queue, "repeat", static_cast<int>(PlayQueueModelEnums::RepeatOff));
#else
        setProp(queue, "repeat", static_cast<int>(PlayQueueModel::RepeatOne));
        setProp(child(queue, "modes"), "stopAfterCurrent", true);
        checkPage(window, QStringLiteral("NowPlayingModesOn"));
        auto *modeButton = window->findChild<QObject *>(QStringLiteral("playbackModeButton"));
        QVERIFY(modeButton);
        QVERIFY(QMetaObject::invokeMethod(modeButton, "clicked"));
        checkPage(window, QStringLiteral("PlaybackModeMenu"));
        QTest::keyClick(window, Qt::Key_Escape);
        setProp(queue, "shuffle", false);
        setProp(queue, "repeat", static_cast<int>(PlayQueueModel::RepeatOff));
#endif
        setProp(child(queue, "modes"), "stopAfterCurrent", false);
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        checkPage(window, QStringLiteral("SongsWithPlayingSong"));

        // A favorite and a rating on the song that plays: hearts in the rows and in the bar. The first song is a favorite on the
        // fake server from the start.
        invoke(fixture.annotationsObject(), "setStarred", invokeR<QVariant>(queue, "item", prop<int>(queue, "currentIndex")), true);
        invoke(fixture.annotationsObject(), "setRating", invokeR<QVariant>(queue, "item", prop<int>(queue, "currentIndex")), 4);
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(prop<Song>(fixture.controllerObject(), "currentSong").id), 15'000);
        checkPage(window, QStringLiteral("SongsWithHearts"));
        // The menu of a song, with the favorite item and the rating.
        auto *songList = itemNamed(window, QStringLiteral("songList"));
        QVERIFY(songList);
        auto *songMenu = songList->findChild<QObject *>(QStringLiteral("songMenu"));
        QVERIFY(songMenu);
        QVERIFY(QMetaObject::invokeMethod(songMenu, "openFor", Q_ARG(QVariant, invokeR<QVariant>(queue, "item", prop<int>(queue, "currentIndex"))), Q_ARG(int, 0)));
        checkPage(window, QStringLiteral("SongMenu"));
        QTest::keyClick(window, Qt::Key_Escape);

        // The side panel with the queue and with the song that plays. Closed again for the next images.
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        checkPage(window, QStringLiteral("PanelQueue"));
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("nowplaying"));
        checkPage(window, QStringLiteral("PanelNowPlaying"));
        // The equalizer with a preset, and with the switch off.
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("equalizer"));
        checkPage(window, QStringLiteral("PanelEqualizerOff"));
        setProp(fixture.equalizerObject(), "enabled", true);
        invoke(fixture.equalizerObject(), "applyPreset", QStringLiteral("rock"));
        checkPage(window, QStringLiteral("PanelEqualizer"));
        invoke(fixture.equalizerObject(), "applyPreset", QStringLiteral("flat"));
        setProp(fixture.equalizerObject(), "enabled", false);
        setProp(fixture.settingsObject(), "sidePanelVisible", false);
        setProp(fixture.settingsObject(), "sidePanelModule", QString());

        // The settings window: every category. The audio category with ReplayGain off and on, and the playback category with the
        // private mode on. The window is a window of its own, so the images come from it.
        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("general"))));
        auto *settings = window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        checkPage(settings, QStringLiteral("SettingsGeneral"));
        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("playback"))));
        checkPage(settings, QStringLiteral("SettingsPlayback"));
        setProp(fixture.scrobblerObject(), "privateMode", true);
        checkPage(settings, QStringLiteral("SettingsPlaybackPrivate"));
        setProp(fixture.scrobblerObject(), "privateMode", false);
        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("audio"))));
#if ARAEPLAY_UI_RUST
        setProp(fixture.replayGainObject(), "mode", 0);
        checkPage(settings, QStringLiteral("SettingsAudioOff"));
        setProp(fixture.replayGainObject(), "mode", 3);
#else
        setProp(fixture.replayGainObject(), "mode", static_cast<int>(ReplayGainSettings::Mode::Off));
        checkPage(settings, QStringLiteral("SettingsAudioOff"));
        setProp(fixture.replayGainObject(), "mode", static_cast<int>(ReplayGainSettings::Mode::Auto));
#endif
        setProp(fixture.replayGainObject(), "preampDb", -1.5);
        setProp(fixture.replayGainObject(), "fallbackDb", -6.0);
        checkPage(settings, QStringLiteral("SettingsAudioReplayGain"));
        cppOnlyResetReplayGain(fixture);
        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("library"))));
        checkPage(settings, QStringLiteral("SettingsLibrary"));
        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, QStringLiteral("server"))));
        checkPage(settings, QStringLiteral("SettingsServer"));
        settings->hide();

        // The pointer over a row of a list.
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));
        QTest::qWait(700);
        QTest::mouseMove(window, QPoint(600, 150));
        checkPage(window, QStringLiteral("ArtistsHover"));

        // A sync that fails shows an error message above the bars.
        server.failingEndpoint = QStringLiteral("getArtists");
        invoke(session, "refresh", true);
        QTRY_VERIFY_WITH_TIMEOUT(!prop<QString>(session, "syncError").isEmpty(), 15'000);
        checkPage(window, QStringLiteral("SyncError"));

        // A search from the field in the header opens the page with the results.
        server.failingEndpoint.clear();
        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("0001"))));
#if ARAEPLAY_UI_RUST
        constexpr int kSearchDone = static_cast<int>(SearchEnums::Done);
#else
        constexpr int kSearchDone = static_cast<int>(Search::Done);
#endif
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(search, "state"), kSearchDone, 15'000);
        QCOMPARE(prop<QVariantList>(search, "artists").size(), 1);
        QCOMPARE(window->property("currentSection").toString(), QStringLiteral("SearchPage"));
        checkPage(window, QStringLiteral("SearchResults"));

        QVERIFY(QMetaObject::invokeMethod(window, "search", Q_ARG(QString, QStringLiteral("no such music"))));
        QTRY_COMPARE_WITH_TIMEOUT(prop<int>(search, "state"), kSearchDone, 15'000);
        QVERIFY(prop<QVariantList>(search, "songs").isEmpty());
        checkPage(window, QStringLiteral("SearchWithoutResults"));
    }

    /// The stream block of the module "Now playing": a row appears only for a value that is known.
    void showsTheStreamOfTheSong()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        QVERIFY(fixture.connectToServer());
        window->resize(1100, 700);
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("nowplaying"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);

        const auto row = [&](const char *name) {
            QQuickItem *item = itemNamed(window, QString::fromLatin1(name));
            return item && item->isVisible() ? item->property("text").toString() : QString();
        };

        // No song: no rows.
        QVERIFY(row("streamSourceRow").isEmpty());
        QVERIFY(row("streamPlayingRow").isEmpty());
        checkPage(window, QStringLiteral("StreamNoSong"));

        // A song with the information. The fake server gives "flac" with 900 kbps. It sends a click track as audio.
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(row("streamPlayingRow").contains(QStringLiteral("kbps")), 15'000);
        QCOMPARE(row("streamSourceRow"), QStringLiteral("FLAC 900 kbps"));
        QCOMPARE(row("streamPlayingRow"), QStringLiteral("PCM 128 kbps, 8 kHz, mono"));
        checkPage(window, QStringLiteral("StreamWithInfo"));

        // A song record without suffix and bit rate: the source row goes, and the stream that plays stays.
        Song unknown = prop<Song>(fixture.controllerObject(), "currentSong");
        unknown.suffix.clear();
        unknown.bitRate = 0;
        playSongs(fixture, {unknown});
        // The new file has the same codec as the old file. The row must still get all values.
        QTRY_COMPARE_WITH_TIMEOUT(row("streamPlayingRow"), QStringLiteral("PCM 128 kbps, 8 kHz, mono"), 15'000);
        QVERIFY(row("streamSourceRow").isEmpty());
        checkPage(window, QStringLiteral("StreamUnknownSource"));

        // The audio stops: the row of the stream that plays goes.
        invoke(fixture.controllerObject(), "stop");
        QTRY_VERIFY_WITH_TIMEOUT(row("streamPlayingRow").isEmpty(), 15'000);
        checkPage(window, QStringLiteral("StreamStopped"));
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
