// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the cases of src/ui/autotests/tst_uilyrics.cpp to the Rust QObject LyricsController (QML name Lyrics, crate
// araeplay_desktop, module lyrics). The core runs on the fake Navidrome server and a fake lrclib.net server, as in the application.
// The case names are the names of tst_uilyrics.cpp.
//
// The window is not in this test (it needs the Rust fixture of the window, slice S29). A case that needs the window checks its
// object part first. Then it stops with QSKIP at the first step that only the window can show, and it names that step. A click on a
// line is the call seekToLine of the object, which is what the click of the window calls.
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

#include <KLocalizedString>

#include <QAbstractItemModel>
#include <QColor>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
constexpr int kLines = 40;
const QString kLyricsRoute = QStringLiteral("/rest/getLyricsBySongId");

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

    /// The objects of one case. Each case has its own folders, so a saved queue or a library of an earlier case is not read.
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
        return linesOf(f)->index(row, 0).data(LyricsModel::TextRole).toString();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void cleanup()
    {
        // The next test uses the closed address of lrclib.net again.
        lyrics_lrclib_address(rustText(QByteArray()));
    }

    void theTabIsInThePanelWithAnIconAndATooltip()
    {
        QSKIP("The tab is a window item: it needs the Rust fixture of the window (slice S29).");
    }

    void emptyStateWithoutSongAndWithoutLyrics()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        QCOMPARE(server.hits(kLyricsRoute), 0);

        startPaused(f, 2);
        QTRY_COMPARE_WITH_TIMEOUT(server.hits(kLyricsRoute), 1, waitMs);
        QTRY_VERIFY(!f.lyrics->property("loading").toBool());
        QVERIFY(!f.lyrics->property("hasLyrics").toBool());
        QSKIP("The empty text and the busy indicator are window items: they need the Rust fixture of the window (slice S29).");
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
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 0);
        QTRY_VERIFY(f.lyrics->property("synced").toBool());
        QCOMPARE(linesOf(f)->rowCount(), kLines);

        auto &controller = controllerOf(f);
        // Before the first line (700 ms): no current line.
        seekPaused(controller, 100);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), -1);
        // The line that starts at 5600 ms is line 7 (the lines start at 700 ms times n + 1).
        seekPaused(controller, 5'700);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), 7);
        QSKIP("The current line of the window and the screenshot are window items: they need the Rust fixture of the window (slice S29).");
    }

    void aScrollByTheUserStopsTheFollowUntilTheLineChangesAfterAPause()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 0);
        QTRY_VERIFY(f.lyrics->property("synced").toBool());

        seekPaused(controllerOf(f), 14'800);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), 20);
        QSKIP("The following of the list, the wheel, and the drag are window items: they need the Rust fixture of the window (slice S29).");
    }

    void unsyncedLyricsAreTextWithoutHighlightAndWithoutSeek()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 1);
        QTRY_VERIFY(f.lyrics->property("hasLyrics").toBool());
        QVERIFY(!f.lyrics->property("synced").toBool());
        QCOMPARE(f.lyrics->property("currentIndex").toInt(), -1);
        auto &controller = controllerOf(f);
        seekPaused(controller, 5'000);
        QTRY_VERIFY(controller.property("positionMs").toLongLong() >= 4'900);
        QCOMPARE(f.lyrics->property("currentIndex").toInt(), -1);
        // A click does not seek: the object refuses the seek of an unsynced line.
        const qint64 before = controller.property("positionMs").toLongLong();
        f.lyrics->seekToLine(1);
        QTest::qWait(300);
        QVERIFY(qAbs(controller.property("positionMs").toLongLong() - before) < 300);
        // An empty line is a gap: the text is empty.
        QCOMPARE(textOfLine(f, 8), QString());
        QSKIP("The highlight of the line and the follow button are window items: they need the Rust fixture of the window (slice S29).");
    }

    void aBusyIndicatorShowsWhileTheLyricsLoad()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        // A short delay: the lookup ends before the case ends, so no request stays in flight for the next case.
        server.lyricsDelayMs = 2'000;
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 0);
        QTRY_VERIFY(f.lyrics->property("loading").toBool());
        QTRY_VERIFY_WITH_TIMEOUT(!f.lyrics->property("loading").toBool(), waitMs);
        QSKIP("The busy indicator is a window item: it needs the Rust fixture of the window (slice S29).");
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
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        Fixture f;
        makeFixture(server, f);
        openModule(f);
        startPaused(f, 0);
        QTRY_VERIFY(f.lyrics->property("synced").toBool());
        seekPaused(controllerOf(f), 3'000);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), 3);
        QSKIP("The width of the lines in the narrow panel is a window item: it needs the Rust fixture of the window (slice S29).");
    }

    void wordLevelLyricsCueProgressionEscapingAndFallback()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        addLyrics(server);
        FakeNavidrome::FakeLyrics wordLyrics;
        wordLyrics.synced = true;
        wordLyrics.kind = QStringLiteral("main");
        wordLyrics.cueLines = {
            {1'000, 3'000, {{1'000, 2'000, QStringLiteral("A & <B> ")}, {2'000, 3'000, QStringLiteral("\"C\"")}}},
            {4'000, 6'000, {{4'000, 5'000, QStringLiteral("Second ")}, {5'000, 6'000, QStringLiteral("line")}}},
        };
        server.lyrics.insert(QStringLiteral("s0-0-2"), wordLyrics);

        Fixture f;
        makeFixture(server, f);
        openModule(f);

        // Song 0 has line-level lyrics only: hasWordTiming is false and the current line has no cues.
        startPaused(f, 0);
        QTRY_VERIFY(f.lyrics->property("synced").toBool());
        QVERIFY(!f.lyrics->property("hasWordTiming").toBool());
        seekPaused(controllerOf(f), 700);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), 0);
        QCOMPARE(textOfLine(f, 0), QStringLiteral("Synced line 0 of the song"));

        // Song 2 has word-level cues with HTML special characters.
        startPaused(f, 2);
        QTRY_VERIFY(f.lyrics->property("hasWordTiming").toBool());
        QCOMPARE(linesOf(f)->rowCount(), 2);
        QVERIFY(linesOf(f)->index(0, 0).data(LyricsModel::HasCuesRole).toBool());
        QCOMPARE(linesOf(f)->index(0, 0).data(LyricsModel::CuesRole).toList().size(), 2);

        const QColor activeColor(QStringLiteral("#112233"));
        const QColor inactiveColor(10, 20, 30, 128);
        const QString htmlBefore = f.lyrics->richTextForLine(0, 1'500, activeColor, inactiveColor);
        QVERIFY(htmlBefore.contains(QStringLiteral("A &amp; &lt;B&gt; ")));
        QVERIFY(htmlBefore.contains(QStringLiteral("&quot;C&quot;")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:#112233\">A &amp; &lt;B&gt; </span>")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:rgba(10,20,30,")));

        const QString htmlAfter = f.lyrics->richTextForLine(0, 2'100, activeColor, inactiveColor);
        QCOMPARE(htmlAfter.count(QStringLiteral("#112233")), 2);

        auto &controller = controllerOf(f);
        seekPaused(controller, 1'200);
        QTRY_COMPARE(f.lyrics->property("currentIndex").toInt(), 0);
        QTRY_VERIFY(f.lyrics->property("positionMs").toLongLong() >= 1'200 && f.lyrics->property("positionMs").toLongLong() < 2'000);
        // Non-current line: its text has no cue span.
        QCOMPARE(textOfLine(f, 1), QStringLiteral("Second line"));

        // Seek into the second cue of line 0: both cues become active.
        seekPaused(controller, 2'200);
        QTRY_VERIFY(f.lyrics->property("positionMs").toLongLong() >= 2'200 && f.lyrics->property("positionMs").toLongLong() < 4'000);
        QSKIP("The label of the line (text format and the rendered text) is a window item: it needs the Rust fixture of the window (slice S29).");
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
        QVERIFY(linesOf(f)->index(0, 0).data(LyricsModel::HasCuesRole).toBool());
        QVERIFY(!linesOf(f)->index(1, 0).data(LyricsModel::HasCuesRole).toBool());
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
    }
};

QTEST_GUILESS_MAIN(TestLyricsControllerRs)
#include "tst_lyricscontroller_rs.moc"
