// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the cases of src/ui/autotests/tst_uilyrics.cpp to the Rust QObject LyricsController (QML name Lyrics, crate
// araeplay_desktop, module lyrics). The core runs on the fake Navidrome server and a fake lrclib.net server, as in the application.
// The case names are the names of tst_uilyrics.cpp.
//
// A case with a window step uses the Rust window (RustUiApp in uifixture.h). A case without a window step uses the scripted
// core with the object only. A click on a line is the call seekToLine of the object, which is what the click of the window calls.
#include "uifixture.h"

#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "core/api/records.h"
#include "testing/metaobjectdump.h"
#include "testing/mockhttpserver.h"
#include "ui/glue/lyricscontroller.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QAbstractItemModel>
#include <QApplication>
#include <QColor>
#include <QDir>
#include <QFile>
#include <QIcon>
#include <QJsonDocument>
#include <QQmlProperty>
#include <QJsonObject>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>
#include <QWheelEvent>

#include <clocale>
#include <cstdint>
#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
constexpr int kLines = 40;
const QString kLyricsRoute = QStringLiteral("/rest/getLyricsBySongId");
// The roles of the lines in both modes: Qt::UserRole + 1 and the three roles after it.
constexpr int kTextRole = 257;
constexpr int kCuesRole = 259;
constexpr int kHasCuesRole = 260;

/// The text of a Rust string argument.
::rust::Str rustText(const QByteArray &text)
{
    return ::rust::Str(text.constData(), static_cast<size_t>(text.size()));
}

/// The record of a song of the fake server (album al0-0), as the library gives it. The UI sends this record on a play, and
/// the lyrics lookup of lrclib needs the artist and the title.
Song songOf(int index)
{
    Song result;
    result.id = QStringLiteral("s0-0-%1").arg(index);
    result.title = QStringLiteral("Song 0000-0-%1").arg(index, 2, 10, QLatin1Char('0'));
    result.artistName = QStringLiteral("Artist 0000");
    result.albumId = QStringLiteral("al0-0");
    result.albumName = QStringLiteral("Album 0000-0");
    result.durationMs = 200'440;
    return result;
}

/// Song 0: synced, 40 lines at 700 ms steps. Song 1: unsynced. Song 2 and the others: none.
void addLyrics(FakeNavidrome &server)
{
    FakeNavidrome::FakeLyrics synced;
    synced.synced = true;
    FakeNavidrome::FakeLyrics plain;
    for (int i = 0; i < kLines; ++i) {
        synced.lines.append({700 * (i + 1), i % 9 == 8 ? QString() : QStringLiteral("Synced line %1 of the song").arg(i)});
        plain.lines.append({0, i % 9 == 8 ? QString() : QStringLiteral("Plain line %1 of the song, a little longer than the others to wrap").arg(i)});
    }
    server.lyrics.insert(QStringLiteral("s0-0-0"), synced);
    server.lyrics.insert(QStringLiteral("s0-0-1"), plain);
}

/// The answer of the fake lrclib.net: the synced and the plain text of one song.
MockResponse lrclibAnswer(const char *body)
{
    MockResponse response;
    response.body = body;
    return response;
}
} // namespace

class TestLyricsControllerRs : public QObject
{
    Q_OBJECT

private:
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    QTemporaryDir m_config;

    /// The objects of one case with the scripted core. Each case has its own folders, so a saved queue or a library of an earlier case is not read.
    struct Fixture {
        QTemporaryDir data;
        QTemporaryDir cache;
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::LyricsController> lyrics;
    };

    /// Make the objects and wait until the backend is ready and its first sync has ended. The lyrics object follows the player.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        QVERIFY(f.data.isValid());
        QVERIFY(f.cache.isValid());
        const std::string data = f.data.path().toStdString();
        const std::string cache = f.cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.lyrics = std::make_unique<Rust::LyricsController>();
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

    static QAbstractItemModel *linesOf(Fixture &f)
    {
        return f.lyrics->property("lines").value<QAbstractItemModel *>();
    }

    /// Play a song of the fake server (album al0-0) and pause it. Wait until the song has a position.
    static void startPaused(Fixture &f, int index)
    {
        const QString id = QStringLiteral("s0-0-%1").arg(index);
        f.playback->playSong(QVariant::fromValue(songOf(index)));
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("currentSong").value<Song>().id, id, waitMs);
        controllerOf(f).pause();
    }

    /// Play a song without a pause (the song changes at once).
    static void playSong(Fixture &f, int index)
    {
        f.playback->playSong(QVariant::fromValue(songOf(index)));
    }

    /// Seek and stay paused. A seek can start the audio again, and the lines would change by themselves.
    static void seekPaused(Rust::PlaybackController &controller, qint64 positionMs)
    {
        controller.seek(positionMs);
        controller.pause();
    }

    /// The module is on the screen (the object part of "the module of the side panel is open").
    static void openModule(Fixture &f)
    {
        f.lyrics->setActive(true);
    }

    /// The lines of a row as the model gives them: the role "text".
    static QString textOfLine(Fixture &f, int row)
    {
        return linesOf(f)->index(row, 0).data(kTextRole).toString();
    }

    // The window steps. They use the window of RustUiApp, as tst_uilyrics.cpp does.

    QString windowConfig(const char *name) const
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

    static bool visible(QQuickWindow *window, const char *name)
    {
        const QQuickItem *item = itemNamed(window, QString::fromLatin1(name));
        return item && item->isVisible();
    }

    static QQuickItem *lineItem(QQuickWindow *window, int row)
    {
        return itemNamed(window, QStringLiteral("lyricLine_%1").arg(row));
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    /// The user turns the wheel of the mouse over a point of the window.
    static void wheel(QQuickWindow *window, const QPoint &point, int angleDelta)
    {
        QWheelEvent event(QPointF(point), QPointF(window->mapToGlobal(point)), QPoint(), QPoint(0, angleDelta), Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
        QCoreApplication::sendEvent(window, &event);
    }

    /// The user drags the list with the pointer by "dy" pixels, and stops before the release, so the list does not flick.
    static void drag(QQuickWindow *window, const QPoint &start, int dy)
    {
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, start);
        for (int step = 1; step <= 4; ++step) {
            QTest::mouseMove(window, start + QPoint(0, dy * step / 4));
            QTest::qWait(20);
        }
        QTest::qWait(200);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier, start + QPoint(0, dy));
    }

    /// The line "row" is in the middle of the list.
    static bool isCentred(QQuickWindow *window, QQuickItem *list, int row)
    {
        const QQuickItem *line = lineItem(window, row);
        return line && qAbs(line->mapToItem(list, QPointF(0, line->height() / 2)).y() - list->height() / 2) < 3;
    }

    static void shot(QQuickWindow *window, const QString &name)
    {
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    static void windowOpenModule(UiFixture &fixture, const QString &module = QStringLiteral("lyrics"))
    {
        setProp(fixture.settingsObject(), "sidePanelModule", module);
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QTest::qWait(700);
    }

    static void windowPlaySong(UiFixture &fixture, int index)
    {
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, index);
    }

    /// The id of the song that the controller plays.
    static QString currentSongId(QObject *controller)
    {
        return prop<QVariant>(controller, "currentSong").value<Song>().id;
    }

    /// Play a song, pause it, and wait until it has a position.
    static void windowStartPaused(UiFixture &fixture, int index)
    {
        windowPlaySong(fixture, index);
        QTRY_VERIFY(prop<bool>(fixture.controllerObject(), "hasSong"));
        QTRY_COMPARE(currentSongId(fixture.controllerObject()), QStringLiteral("s0-0-%1").arg(index));
        invoke(fixture.controllerObject(), "pause");
    }

    static void windowSeekPaused(QObject *controller, qint64 positionMs)
    {
        invoke(controller, "seek", positionMs);
        invoke(controller, "pause");
    }

    /// The lines of the lyrics object. The model has the roles of kTextRole, kCuesRole, and kHasCuesRole.
    static QAbstractItemModel *lyricLines(QObject *lyrics)
    {
        return prop<QAbstractItemModel *>(lyrics, "lines");
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(qEnvironmentVariable("ARAEPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    void cleanup()
    {
        // The core of a case stays up after a scripted case. The next case makes its own core, so the core stops here.
        stop_test_app();
        // The next test uses the closed address of lrclib.net again.
        lyrics_lrclib_address(rustText(QByteArray()));
    }

    void theTabIsInThePanelWithAnIconAndATooltip()
    {
        UiFixture fixture(windowConfig("tab"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        windowOpenModule(fixture, QStringLiteral("queue"));
        QQuickItem *tab = itemNamed(fixture.window, QStringLiteral("panelTab_lyrics"));
        QVERIFY(tab);
        QCOMPARE(QQmlProperty(tab, QStringLiteral("icon.name")).read().toString(), QStringLiteral("view-media-lyrics"));
        QCOMPARE(QQmlProperty(tab, QStringLiteral("display")).read().toInt(), 0); // IconOnly
        click(fixture.window, tab);
        QTRY_COMPARE(prop<QString>(fixture.settingsObject(), "sidePanelModule"), QStringLiteral("lyrics"));
        QTRY_VERIFY(visible(fixture.window, "lyricsEmpty"));
    }

    void emptyStateWithoutSongAndWithoutLyrics()
    {
        UiFixture fixture(windowConfig("empty"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        QQuickItem *empty = itemNamed(fixture.window, QStringLiteral("lyricsEmpty"));
        QVERIFY(empty && empty->isVisible());
        QCOMPARE(empty->property("text").toString(), QStringLiteral("No lyrics"));
        QVERIFY(!visible(fixture.window, "lyricsList"));
        QVERIFY(!visible(fixture.window, "lyricsBusy"));
        QCOMPARE(fixture.server.hits(kLyricsRoute), 0);

        windowStartPaused(fixture, 2);
        QTRY_COMPARE(fixture.server.hits(kLyricsRoute), 1);
        QTRY_VERIFY(!prop<bool>(lyrics, "loading"));
        QVERIFY(visible(fixture.window, "lyricsEmpty"));
        QVERIFY(!prop<bool>(lyrics, "hasLyrics"));
        shot(fixture.window, QStringLiteral("empty"));
    }

    void noLookupWhileThePanelIsClosedAndALookupWhenItOpens()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        // The module is not on the screen: no lookup.
        f.lyrics->setActive(false);
        startPaused(f, 0);
        QTest::qWait(500);
        QCOMPARE(server.hits(kLyricsRoute), 0);
        // Another module is on the screen (the module is off too): no lookup either.
        playSong(f, 1);
        QTRY_COMPARE(controllerOf(f).property("currentSong").value<Song>().id, QStringLiteral("s0-0-1"));
        QTest::qWait(300);
        QCOMPARE(server.hits(kLyricsRoute), 0);

        openModule(f);
        QTRY_COMPARE(server.hits(kLyricsRoute), 1);
        QTRY_VERIFY(f.lyrics->property("hasLyrics").toBool());
        // The song changes while the module is on the screen: a lookup for the new song. The first song is still not asked for.
        playSong(f, 0);
        QTRY_COMPARE(server.hits(kLyricsRoute), 2);
        QTRY_VERIFY(f.lyrics->property("synced").toBool());
        // The cache answers the next time.
        playSong(f, 1);
        QTRY_VERIFY(!f.lyrics->property("synced").toBool() && f.lyrics->property("hasLyrics").toBool());
        QTest::qWait(200);
        QCOMPARE(server.hits(kLyricsRoute), 2);
    }

    void syncedLyricsHighlightTheCurrentLineAndAClickSeeks()
    {
        UiFixture fixture(windowConfig("synced"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        windowStartPaused(fixture, 0);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(prop<bool>(lyrics, "synced"));
        QTRY_VERIFY(visible(window, "lyricsList"));
        QVERIFY(!visible(window, "lyricsEmpty"));
        QVERIFY(!visible(window, "lyricsBusy"));
        QCOMPARE(lyricLines(lyrics)->rowCount(), kLines);

        QObject *controller = fixture.controllerObject();
        // Before the first line (700 ms): no current line.
        windowSeekPaused(controller, 100);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), -1);
        // The line that starts at 5600 ms is line 7 (the lines start at 700 ms times n + 1).
        windowSeekPaused(controller, 5'700);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 7);
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = lineItem(window, 7)) != nullptr);
        QVERIFY(line->property("current").toBool());
        QVERIFY(!lineItem(window, 6)->property("current").toBool());
        QTest::qWait(700);
        shot(window, QStringLiteral("synced-highlight"));

        // After the last line.
        windowSeekPaused(controller, 29'000);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), kLines - 1);

        // A click on a line seeks to its start: line 12 starts at 9100 ms.
        QVERIFY(prop<bool>(lyrics, "canSeek"));
        windowSeekPaused(controller, 10'000);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 13);
        QTest::qWait(500);
        QTRY_VERIFY((line = lineItem(window, 12)) != nullptr);
        click(window, line);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 12);
        QVERIFY(prop<qint64>(controller, "positionMs") >= 9'100 && prop<qint64>(controller, "positionMs") < 9'800);
    }

    void aScrollByTheUserStopsTheFollowUntilTheLineChangesAfterAPause()
    {
        UiFixture fixture(windowConfig("scroll"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 500);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        windowStartPaused(fixture, 0);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(prop<bool>(lyrics, "synced"));
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(window, QStringLiteral("lyricsList"))) != nullptr && list->isVisible());
        QQuickItem *content = list->parentItem();
        content->setProperty("resumeDelay", 60'000);
        QObject *controller = fixture.controllerObject();

        windowSeekPaused(controller, 14'800);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 20);
        QTRY_VERIFY(content->property("following").toBool());
        // The current line is in the middle of the list.
        // The position of the player can move a little after a seek, so the check asks for the current line each time.
        QTRY_VERIFY(isCentred(window, list, prop<int>(lyrics, "currentIndex")));
        QVERIFY(!visible(window, "lyricsFollowButton"));

        // The user scrolls with the wheel: the list stays where it is while the line changes.
        const QPoint centre = list->mapToScene(QPointF(list->width() / 2, list->height() / 2)).toPoint();
        wheel(window, centre, 240);
        QTRY_VERIFY(!content->property("following").toBool());
        QTRY_VERIFY(visible(window, "lyricsFollowButton"));
        shot(window, QStringLiteral("scrolled-follow-button"));
        // The wheel makes a short flick. Wait until the list has stopped.
        QTest::qWait(800);
        QTRY_VERIFY(!list->property("moving").toBool());
        const double scrolledY = list->property("contentY").toDouble();
        windowSeekPaused(controller, 15'500);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 21);
        QTest::qWait(150);
        QCOMPARE(list->property("contentY").toDouble(), scrolledY);
        QVERIFY(!content->property("following").toBool());

        // The button follows again at once.
        click(window, itemNamed(window, QStringLiteral("lyricsFollowButton")));
        QTRY_VERIFY(content->property("following").toBool());
        QTRY_VERIFY(!visible(window, "lyricsFollowButton"));
        // The position of the player can move a little after a seek, so the check asks for the current line each time.
        QTRY_VERIFY(isCentred(window, list, prop<int>(lyrics, "currentIndex")));

        // After a scroll and a pause, the next change of the line follows again.
        content->setProperty("resumeDelay", 300);
        drag(window, centre, -100);
        QTRY_VERIFY(!content->property("following").toBool());
        QTRY_VERIFY(!list->property("moving").toBool());
        QTest::qWait(500);
        windowSeekPaused(controller, 16'200);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 22);
        QTRY_VERIFY(content->property("following").toBool());
    }

    void unsyncedLyricsAreTextWithoutHighlightAndWithoutSeek()
    {
        UiFixture fixture(windowConfig("unsynced"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        windowStartPaused(fixture, 1);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(prop<bool>(lyrics, "hasLyrics"));
        QVERIFY(!prop<bool>(lyrics, "synced"));
        QTRY_VERIFY(visible(window, "lyricsList"));
        QCOMPARE(prop<int>(lyrics, "currentIndex"), -1);
        QObject *controller = fixture.controllerObject();
        windowSeekPaused(controller, 5'000);
        QTRY_VERIFY(prop<qint64>(controller, "positionMs") >= 4'900);
        QCOMPARE(prop<int>(lyrics, "currentIndex"), -1);
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = lineItem(window, 1)) != nullptr);
        QVERIFY(!line->property("current").toBool());
        // A click does not seek: the object refuses the seek of an unsynced line.
        const qint64 before = prop<qint64>(controller, "positionMs");
        invoke(lyrics, "seekToLine", 1);
        QTest::qWait(300);
        QVERIFY(qAbs(prop<qint64>(controller, "positionMs") - before) < 300);
        // The click of the window does not seek either.
        const qint64 beforeClick = prop<qint64>(controller, "positionMs");
        click(window, line);
        QTest::qWait(300);
        QVERIFY(qAbs(prop<qint64>(controller, "positionMs") - beforeClick) < 300);
        // An empty line is a gap: the text is empty.
        QCOMPARE(lyricLines(lyrics)->index(8, 0).data(kTextRole).toString(), QString());
        QVERIFY(!visible(window, "lyricsFollowButton"));
        shot(window, QStringLiteral("unsynced"));
    }

    void aBusyIndicatorShowsWhileTheLyricsLoad()
    {
        UiFixture fixture(windowConfig("loading"));
        addLyrics(fixture.server);
        // A delay of 5 s: the busy indicator has time to show, and the lookup ends before the case ends.
        fixture.server.lyricsDelayMs = 5'000;
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        windowStartPaused(fixture, 0);
        QTRY_VERIFY(prop<bool>(lyrics, "loading"));
        QTRY_VERIFY(visible(fixture.window, "lyricsBusy"));
        QVERIFY(!visible(fixture.window, "lyricsEmpty"));
        QVERIFY(!visible(fixture.window, "lyricsList"));
        shot(fixture.window, QStringLiteral("loading"));
        QTRY_VERIFY_WITH_TIMEOUT(!prop<bool>(lyrics, "loading"), waitMs);
    }

    void theLookupOnLrclibFollowsTheSetting()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        MockHttpServer lrclib;
        QVERIFY(lrclib.start());
        lrclib.setHandler([](const MockRequest &) {
            return lrclibAnswer(R"({"plainLyrics":"From the service","syncedLyrics":"[00:01.00] From the service\n[00:03.00] Second"})");
        });
        const QByteArray address = lrclib.url().toString().toUtf8();
        lyrics_lrclib_address(rustText(address));
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 2);
        QTRY_VERIFY(!f.lyrics->property("loading").toBool());
        QCOMPARE(lrclib.requests().size(), 0);
        QVERIFY(!f.lyrics->property("hasLyrics").toBool());

        f.lyrics->setLookupOnLrclib(true);
        QTRY_VERIFY(f.lyrics->property("hasLyrics").toBool());
        QVERIFY(f.lyrics->property("synced").toBool());
        QCOMPARE(lrclib.requests().size(), 1);
        // The core writes a space of the query as "+" (form encoding). FullyDecoded keeps "+", so it is read as a space here.
        const QString track = lrclib.requests().constFirst().query.queryItemValue(QStringLiteral("track_name"), QUrl::FullyDecoded).replace(QLatin1Char('+'), QLatin1Char(' '));
        QCOMPARE(track, QStringLiteral("Song 0000-0-02"));
    }

    void narrowPanelAndLongLines()
    {
        UiFixture fixture(windowConfig("narrow"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(600, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);
        windowStartPaused(fixture, 0);
        QTRY_VERIFY(prop<bool>(lyrics, "synced"));
        windowSeekPaused(fixture.controllerObject(), 3'000);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 3);
        QTest::qWait(700);
        shot(fixture.window, QStringLiteral("narrow"));
        QQuickItem *list = itemNamed(fixture.window, QStringLiteral("lyricsList"));
        QVERIFY(list);
        // No line is wider than the list.
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = lineItem(fixture.window, 3)) != nullptr);
        QVERIFY(line->width() <= list->width());
    }

    void wordLevelLyricsCueProgressionEscapingAndFallback()
    {
        UiFixture fixture(windowConfig("wordcues"));
        addLyrics(fixture.server);
        FakeNavidrome::FakeLyrics wordLyrics;
        wordLyrics.synced = true;
        wordLyrics.kind = QStringLiteral("main");
        wordLyrics.cueLines = {
            {1'000, 3'000, {{1'000, 2'000, QStringLiteral("A & <B> ")}, {2'000, 3'000, QStringLiteral("\"C\"")}}},
            {4'000, 6'000, {{4'000, 5'000, QStringLiteral("Second ")}, {5'000, 6'000, QStringLiteral("line")}}},
        };
        fixture.server.lyrics.insert(QStringLiteral("s0-0-2"), wordLyrics);

        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        QObject *lyrics = fixture.lyricsObject();
        windowOpenModule(fixture);

        // Song 0 has line-level lyrics only: hasWordTiming is false and the current line uses PlainText.
        windowStartPaused(fixture, 0);
        QTRY_VERIFY(prop<bool>(lyrics, "synced"));
        QVERIFY(!prop<bool>(lyrics, "hasWordTiming"));
        windowSeekPaused(fixture.controllerObject(), 700);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 0);
        QQuickItem *plainLabel = nullptr;
        QTRY_VERIFY((plainLabel = itemNamed(fixture.window, QStringLiteral("lyricLabel_0"))) != nullptr);
        QCOMPARE(plainLabel->property("textFormat").toInt(), int(Qt::PlainText));
        QCOMPARE(plainLabel->property("text").toString(), QStringLiteral("Synced line 0 of the song"));
        QCOMPARE(lyricLines(lyrics)->index(0, 0).data(kTextRole).toString(), QStringLiteral("Synced line 0 of the song"));

        // Song 2 has word-level cues with HTML special characters.
        windowStartPaused(fixture, 2);
        QTRY_VERIFY(prop<bool>(lyrics, "hasWordTiming"));
        QCOMPARE(lyricLines(lyrics)->rowCount(), 2);
        QVERIFY(lyricLines(lyrics)->index(0, 0).data(kHasCuesRole).toBool());
        QCOMPARE(lyricLines(lyrics)->index(0, 0).data(kCuesRole).toList().size(), 2);

        const QColor activeColor(QStringLiteral("#112233"));
        const QColor inactiveColor(10, 20, 30, 128);
        const QString htmlBefore = invokeR<QString>(lyrics, "richTextForLine", 0, std::int64_t(1'500), activeColor, inactiveColor);
        QVERIFY(htmlBefore.contains(QStringLiteral("A &amp; &lt;B&gt; ")));
        QVERIFY(htmlBefore.contains(QStringLiteral("&quot;C&quot;")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:#112233\">A &amp; &lt;B&gt; </span>")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:rgba(10,20,30,")));

        const QString htmlAfter = invokeR<QString>(lyrics, "richTextForLine", 0, std::int64_t(2'100), activeColor, inactiveColor);
        QCOMPARE(htmlAfter.count(QStringLiteral("#112233")), 2);

        QObject *controller = fixture.controllerObject();
        windowSeekPaused(controller, 1'200);
        QTRY_COMPARE(prop<int>(lyrics, "currentIndex"), 0);
        QTRY_VERIFY(prop<qint64>(lyrics, "positionMs") >= 1'200 && prop<qint64>(lyrics, "positionMs") < 2'000);

        QQuickItem *label0 = nullptr;
        QQuickItem *label1 = nullptr;
        QTRY_VERIFY((label0 = itemNamed(fixture.window, QStringLiteral("lyricLabel_0"))) != nullptr);
        QTRY_VERIFY((label1 = itemNamed(fixture.window, QStringLiteral("lyricLabel_1"))) != nullptr);
        QCOMPARE(label0->property("textFormat").toInt(), int(Qt::RichText));
        const QString renderedAtCue0 = label0->property("text").toString();
        QVERIFY(renderedAtCue0.contains(QStringLiteral("A &amp; &lt;B&gt; ")));
        QVERIFY(renderedAtCue0.contains(QStringLiteral("rgba(")));
        // Non-current line stays PlainText even though it has cues.
        QCOMPARE(label1->property("textFormat").toInt(), int(Qt::PlainText));
        QCOMPARE(label1->property("text").toString(), QStringLiteral("Second line"));
        // Non-current line: its text has no cue span.
        QCOMPARE(lyricLines(lyrics)->index(1, 0).data(kTextRole).toString(), QStringLiteral("Second line"));

        // Seek into the second cue of line 0: both cues become active.
        windowSeekPaused(controller, 2'200);
        QTRY_VERIFY(prop<qint64>(lyrics, "positionMs") >= 2'200 && prop<qint64>(lyrics, "positionMs") < 4'000);
        QTRY_VERIFY(!label0->property("text").toString().contains(QStringLiteral("rgba(")));
    }

    void enhancedLrcFromLrclibProvidesWordTiming()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        MockHttpServer lrclib;
        QVERIFY(lrclib.start());
        lrclib.setHandler([](const MockRequest &) {
            return lrclibAnswer(R"({"syncedLyrics":"[00:01.00]<00:01.00>One <00:01.50>two\n[00:03.00]Plain line"})");
        });
        const QByteArray address = lrclib.url().toString().toUtf8();
        lyrics_lrclib_address(rustText(address));
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        f.lyrics->setLookupOnLrclib(true);
        startPaused(f, 2);
        QTRY_VERIFY(f.lyrics->property("hasLyrics").toBool());
        QVERIFY(f.lyrics->property("synced").toBool());
        QVERIFY(f.lyrics->property("hasWordTiming").toBool());
        QVERIFY(linesOf(f)->index(0, 0).data(kHasCuesRole).toBool());
        QVERIFY(!linesOf(f)->index(1, 0).data(kHasCuesRole).toBool());
        QCOMPARE(textOfLine(f, 0), QStringLiteral("One two"));
        const QString html = f.lyrics->richTextForLine(0, 1'200, QColor(QStringLiteral("#ffffff")), QColor(QStringLiteral("#888888")));
        QVERIFY(html.contains(QStringLiteral("<span style=\"color:#ffffff\">One </span>")));
        QVERIFY(html.contains(QStringLiteral("<span style=\"color:#888888\">two</span>")));
    }

    void theContractOfLyricsControllerStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/LyricsController.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "LyricsController.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::LyricsController::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    void theRolesOfTheLinesStayTheSame()
    {
        Rust::LyricsModel model;
        const auto names = model.roleNames();
        QCOMPARE(names.value(LyricsModel::TextRole), QByteArray("text"));
        QCOMPARE(names.value(LyricsModel::StartMsRole), QByteArray("startMs"));
        QCOMPARE(names.value(LyricsModel::CuesRole), QByteArray("cues"));
        QCOMPARE(names.value(LyricsModel::HasCuesRole), QByteArray("hasCues"));
        QCOMPARE(int(names.size()), 4);
        // The constants of the cases have the numbers of the roles.
        QCOMPARE(int(LyricsModel::TextRole), kTextRole);
        QCOMPARE(int(LyricsModel::CuesRole), kCuesRole);
        QCOMPARE(int(LyricsModel::HasCuesRole), kHasCuesRole);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestLyricsControllerRs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_lyricscontroller_rs.moc"
