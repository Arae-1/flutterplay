// SPDX-License-Identifier: GPL-3.0-or-later
// The module "Lyrics" of the side panel, with a fake Navidrome server and a fake LRCLIB server.

#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQmlProperty>
#include <QQuickItem>
#include <QWheelEvent>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;

class TestUiLyrics : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static constexpr int kLines = 40;

    QString configFile(const char *name) const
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

    void shot(QQuickWindow *window, const QString &name)
    {
        const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    /// Song 0: synced, 40 lines at 700 ms steps. Song 1: unsynced. Song 2 and the others: none.
    static void addLyrics(Testing::FakeNavidrome &server)
    {
        Testing::FakeNavidrome::FakeLyrics synced;
        synced.synced = true;
        Testing::FakeNavidrome::FakeLyrics plain;
        for (int i = 0; i < kLines; ++i) {
            synced.lines.append({700 * (i + 1), i % 9 == 8 ? QString() : QStringLiteral("Synced line %1 of the song").arg(i)});
            plain.lines.append({0, i % 9 == 8 ? QString() : QStringLiteral("Plain line %1 of the song, a little longer than the others to wrap").arg(i)});
        }
        server.lyrics.insert(QStringLiteral("s0-0-0"), synced);
        server.lyrics.insert(QStringLiteral("s0-0-1"), plain);
    }

    void openModule(UiFixture &fixture, const QString &module = QStringLiteral("lyrics"))
    {
        fixture.settings.setSidePanelModule(module);
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(700);
    }

    static void playSong(UiFixture &fixture, int index)
    {
        fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, index);
    }

    /// Play a song, pause it, and wait until it has a position.
    static void startPaused(UiFixture &fixture, int index)
    {
        playSong(fixture, index);
        QTRY_VERIFY(fixture.playback.controller()->hasSong());
        QTRY_COMPARE(fixture.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-%1").arg(index));
        fixture.playback.controller()->pause();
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

    /// Seek and stay paused. A seek can start the audio again, and the lines would change by themselves.
    static void seekPaused(PlaybackController *controller, qint64 positionMs)
    {
        controller->seek(positionMs);
        controller->pause();
    }

    static QQuickItem *lineItem(QQuickWindow *window, int row)
    {
        return itemNamed(window, QStringLiteral("lyricLine_%1").arg(row));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(qEnvironmentVariable("ARAEPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    void theTabIsInThePanelWithAnIconAndATooltip()
    {
        UiFixture fixture(configFile("tab"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture, QStringLiteral("queue"));
        QQuickItem *tab = itemNamed(fixture.window, QStringLiteral("panelTab_lyrics"));
        QVERIFY(tab);
        QCOMPARE(QQmlProperty(tab, QStringLiteral("icon.name")).read().toString(), QStringLiteral("view-media-lyrics"));
        QCOMPARE(QQmlProperty(tab, QStringLiteral("display")).read().toInt(), 0); // IconOnly
        click(fixture.window, tab);
        QTRY_COMPARE(fixture.settings.sidePanelModule(), QStringLiteral("lyrics"));
        QTRY_VERIFY(visible(fixture.window, "lyricsEmpty"));
    }

    void emptyStateWithoutSongAndWithoutLyrics()
    {
        UiFixture fixture(configFile("empty"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        QQuickItem *empty = itemNamed(fixture.window, QStringLiteral("lyricsEmpty"));
        QVERIFY(empty && empty->isVisible());
        QCOMPARE(empty->property("text").toString(), QStringLiteral("No lyrics"));
        QVERIFY(!visible(fixture.window, "lyricsList"));
        QVERIFY(!visible(fixture.window, "lyricsBusy"));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);

        startPaused(fixture, 2);
        QTRY_COMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
        QTRY_VERIFY(!fixture.lyrics->isLoading());
        QVERIFY(visible(fixture.window, "lyricsEmpty"));
        QVERIFY(!fixture.lyrics->hasLyrics());
        shot(fixture.window, QStringLiteral("empty"));
    }

    void noLookupWhileThePanelIsClosedAndALookupWhenItOpens()
    {
        UiFixture fixture(configFile("lazy"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        fixture.settings.setSidePanelModule(QStringLiteral("lyrics"));
        fixture.settings.setSidePanelVisible(false);
        startPaused(fixture, 0);
        QTest::qWait(500);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);
        // Another module is on the screen: no lookup either.
        openModule(fixture, QStringLiteral("queue"));
        playSong(fixture, 1);
        QTRY_COMPARE(fixture.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QTest::qWait(300);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);

        openModule(fixture);
        QTRY_COMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
        QTRY_VERIFY(fixture.lyrics->hasLyrics());
        // The song changes while the module is on the screen: a lookup for the new song. The first song is still not asked for.
        playSong(fixture, 0);
        QTRY_COMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 2);
        QTRY_VERIFY(fixture.lyrics->isSynced());
        // The cache answers the next time.
        playSong(fixture, 1);
        QTRY_VERIFY(!fixture.lyrics->isSynced() && fixture.lyrics->hasLyrics());
        QTest::qWait(200);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getLyricsBySongId")), 2);
    }

    void syncedLyricsHighlightTheCurrentLineAndAClickSeeks()
    {
        UiFixture fixture(configFile("synced"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        startPaused(fixture, 0);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(fixture.lyrics->isSynced());
        QTRY_VERIFY(visible(window, "lyricsList"));
        QVERIFY(!visible(window, "lyricsEmpty"));
        QVERIFY(!visible(window, "lyricsBusy"));
        QCOMPARE(fixture.lyrics->lines()->rowCount(), kLines);

        PlaybackController *controller = fixture.playback.controller();
        // Before the first line (700 ms): no current line.
        seekPaused(controller, 100);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), -1);
        // The line that starts at 5600 ms is line 7 (the lines start at 700 ms times n + 1).
        seekPaused(controller, 5'700);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 7);
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = lineItem(window, 7)) != nullptr);
        QVERIFY(line->property("current").toBool());
        QVERIFY(!lineItem(window, 6)->property("current").toBool());
        QTest::qWait(700);
        shot(window, QStringLiteral("synced-highlight"));

        // After the last line.
        seekPaused(controller, 29'000);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), kLines - 1);

        // A click on a line seeks to its start: line 12 starts at 9100 ms.
        QVERIFY(fixture.lyrics->canSeek());
        seekPaused(controller, 10'000);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 13);
        QTest::qWait(500);
        QTRY_VERIFY((line = lineItem(window, 12)) != nullptr);
        click(window, line);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 12);
        QVERIFY(controller->positionMs() >= 9'100 && controller->positionMs() < 9'800);
    }

    void aScrollByTheUserStopsTheFollowUntilTheLineChangesAfterAPause()
    {
        UiFixture fixture(configFile("scroll"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 500);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        startPaused(fixture, 0);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(fixture.lyrics->isSynced());
        QQuickItem *list = nullptr;
        QTRY_VERIFY((list = itemNamed(window, QStringLiteral("lyricsList"))) != nullptr && list->isVisible());
        QQuickItem *content = list->parentItem();
        content->setProperty("resumeDelay", 60'000);
        PlaybackController *controller = fixture.playback.controller();

        seekPaused(controller, 14'800);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 20);
        QTRY_VERIFY(content->property("following").toBool());
        // The current line is in the middle of the list.
        // The position of the player can move a little after a seek, so the check asks for the current line each time.
        QTRY_VERIFY(isCentred(window, list, fixture.lyrics->currentIndex()));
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
        seekPaused(controller, 15'500);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 21);
        QTest::qWait(150);
        QCOMPARE(list->property("contentY").toDouble(), scrolledY);
        QVERIFY(!content->property("following").toBool());

        // The button follows again at once.
        click(window, itemNamed(window, QStringLiteral("lyricsFollowButton")));
        QTRY_VERIFY(content->property("following").toBool());
        QTRY_VERIFY(!visible(window, "lyricsFollowButton"));
        // The position of the player can move a little after a seek, so the check asks for the current line each time.
        QTRY_VERIFY(isCentred(window, list, fixture.lyrics->currentIndex()));

        // After a scroll and a pause, the next change of the line follows again.
        content->setProperty("resumeDelay", 300);
        drag(window, centre, -100);
        QTRY_VERIFY(!content->property("following").toBool());
        QTRY_VERIFY(!list->property("moving").toBool());
        QTest::qWait(500);
        seekPaused(controller, 16'200);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 22);
        QTRY_VERIFY(content->property("following").toBool());
    }

    void unsyncedLyricsAreTextWithoutHighlightAndWithoutSeek()
    {
        UiFixture fixture(configFile("unsynced"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        startPaused(fixture, 1);
        QQuickWindow *window = fixture.window;
        QTRY_VERIFY(fixture.lyrics->hasLyrics());
        QVERIFY(!fixture.lyrics->isSynced());
        QTRY_VERIFY(visible(window, "lyricsList"));
        QCOMPARE(fixture.lyrics->currentIndex(), -1);
        PlaybackController *controller = fixture.playback.controller();
        seekPaused(controller, 5'000);
        QTRY_VERIFY(controller->positionMs() >= 4'900);
        QCOMPARE(fixture.lyrics->currentIndex(), -1);
        QQuickItem *line = nullptr;
        QTRY_VERIFY((line = lineItem(window, 1)) != nullptr);
        QVERIFY(!line->property("current").toBool());
        // A click does not seek.
        const qint64 before = controller->positionMs();
        click(window, line);
        QTest::qWait(300);
        QVERIFY(qAbs(controller->positionMs() - before) < 300);
        // An empty line is a gap: the text is empty.
        QCOMPARE(fixture.lyrics->lines()->index(8, 0).data(Qt::UserRole + 1).toString(), QString());
        QVERIFY(!visible(window, "lyricsFollowButton"));
        shot(window, QStringLiteral("unsynced"));
    }

    void aBusyIndicatorShowsWhileTheLyricsLoad()
    {
        UiFixture fixture(configFile("loading"));
        addLyrics(fixture.server);
        fixture.server.lyricsDelayMs = 60'000;
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        startPaused(fixture, 0);
        QTRY_VERIFY(fixture.lyrics->isLoading());
        QTRY_VERIFY(visible(fixture.window, "lyricsBusy"));
        QVERIFY(!visible(fixture.window, "lyricsEmpty"));
        QVERIFY(!visible(fixture.window, "lyricsList"));
        shot(fixture.window, QStringLiteral("loading"));
    }

    void theLookupOnLrclibFollowsTheSetting()
    {
        UiFixture fixture(configFile("lrclib"));
        QVERIFY(fixture.load());
        Testing::MockHttpServer lrclib;
        QVERIFY(lrclib.start());
        lrclib.setHandler([](const Testing::MockRequest &) {
            Testing::MockResponse response;
            response.body = R"({"plainLyrics":"From the service","syncedLyrics":"[00:01.00] From the service\n[00:03.00] Second"})";
            return response;
        });
        LrclibClient::Options options;
        options.baseUrl = lrclib.url();
        options.allowPlainHttp = true;
        // The fixture made its controller with the unreachable address. A second controller uses the fake service.
        LyricsController controller(&fixture.session, &fixture.playback, options);
        QVERIFY(fixture.connectToServer());
        controller.setActive(true);
        startPaused(fixture, 2);
        QTRY_VERIFY(!controller.isLoading());
        QCOMPARE(lrclib.requests().size(), 0);
        QVERIFY(!controller.hasLyrics());

        controller.setLookupOnLrclib(true);
        QTRY_VERIFY(controller.hasLyrics());
        QVERIFY(controller.isSynced());
        QCOMPARE(lrclib.requests().size(), 1);
        QCOMPARE(lrclib.requests().constFirst().query.queryItemValue(QStringLiteral("track_name"), QUrl::FullyDecoded), QStringLiteral("Song 0000-0-02"));
    }

    void narrowPanelAndLongLines()
    {
        UiFixture fixture(configFile("narrow"));
        addLyrics(fixture.server);
        QVERIFY(fixture.load());
        fixture.window->resize(600, 700);
        QVERIFY(fixture.connectToServer());
        openModule(fixture);
        startPaused(fixture, 0);
        QTRY_VERIFY(fixture.lyrics->isSynced());
        seekPaused(fixture.playback.controller(), 3'000);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 3);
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
        UiFixture fixture(configFile("wordcues"));
        addLyrics(fixture.server);
        Testing::FakeNavidrome::FakeLyrics wordLyrics;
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
        openModule(fixture);

        // Song 0 has line-level lyrics only: hasWordTiming is false and current line uses PlainText.
        startPaused(fixture, 0);
        QTRY_VERIFY(fixture.lyrics->isSynced());
        QVERIFY(!fixture.lyrics->hasWordTiming());
        seekPaused(fixture.playback.controller(), 700);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 0);
        QQuickItem *plainLabel = nullptr;
        QTRY_VERIFY((plainLabel = itemNamed(fixture.window, QStringLiteral("lyricLabel_0"))) != nullptr);
        QCOMPARE(plainLabel->property("textFormat").toInt(), int(Qt::PlainText));
        QCOMPARE(plainLabel->property("text").toString(), QStringLiteral("Synced line 0 of the song"));

        // Song 2 has word-level cues with HTML special characters.
        startPaused(fixture, 2);
        QTRY_VERIFY(fixture.lyrics->hasWordTiming());
        QCOMPARE(fixture.lyrics->lines()->rowCount(), 2);
        QVERIFY(fixture.lyrics->lines()->index(0, 0).data(LyricsModel::HasCuesRole).toBool());
        QCOMPARE(fixture.lyrics->lines()->index(0, 0).data(LyricsModel::CuesRole).toList().size(), 2);

        const QColor activeColor(QStringLiteral("#112233"));
        const QColor inactiveColor(10, 20, 30, 128);
        const QString htmlBefore = fixture.lyrics->richTextForLine(0, 1'500, activeColor, inactiveColor);
        QVERIFY(htmlBefore.contains(QStringLiteral("A &amp; &lt;B&gt; ")));
        QVERIFY(htmlBefore.contains(QStringLiteral("&quot;C&quot;")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:#112233\">A &amp; &lt;B&gt; </span>")));
        QVERIFY(htmlBefore.contains(QStringLiteral("style=\"color:rgba(10,20,30,")));

        const QString htmlAfter = fixture.lyrics->richTextForLine(0, 2'100, activeColor, inactiveColor);
        QCOMPARE(htmlAfter.count(QStringLiteral("#112233")), 2);

        PlaybackController *controller = fixture.playback.controller();
        seekPaused(controller, 1'200);
        QTRY_COMPARE(fixture.lyrics->currentIndex(), 0);
        QTRY_VERIFY(fixture.lyrics->positionMs() >= 1'200 && fixture.lyrics->positionMs() < 2'000);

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

        // Seek into the second cue of line 0: both cues become active.
        seekPaused(controller, 2'200);
        QTRY_VERIFY(fixture.lyrics->positionMs() >= 2'200 && fixture.lyrics->positionMs() < 4'000);
        QTRY_VERIFY(!label0->property("text").toString().contains(QStringLiteral("rgba(")));
    }

    void enhancedLrcFromLrclibProvidesWordTiming()
    {
        UiFixture fixture(configFile("lrcword"));
        QVERIFY(fixture.load());
        Testing::MockHttpServer lrclib;
        QVERIFY(lrclib.start());
        lrclib.setHandler([](const Testing::MockRequest &) {
            Testing::MockResponse response;
            response.body = R"({"syncedLyrics":"[00:01.00]<00:01.00>One <00:01.50>two\n[00:03.00]Plain line"})";
            return response;
        });
        LrclibClient::Options options;
        options.baseUrl = lrclib.url();
        options.allowPlainHttp = true;
        LyricsController controller(&fixture.session, &fixture.playback, options);
        QVERIFY(fixture.connectToServer());
        controller.setActive(true);
        controller.setLookupOnLrclib(true);
        startPaused(fixture, 2);
        QTRY_VERIFY(controller.hasLyrics());
        QVERIFY(controller.isSynced());
        QVERIFY(controller.hasWordTiming());
        QVERIFY(controller.lines()->index(0, 0).data(LyricsModel::HasCuesRole).toBool());
        QVERIFY(!controller.lines()->index(1, 0).data(LyricsModel::HasCuesRole).toBool());
        QCOMPARE(controller.lines()->index(0, 0).data(LyricsModel::TextRole).toString(), QStringLiteral("One two"));
        const QString html = controller.richTextForLine(0, 1'200, QColor(QStringLiteral("#ffffff")), QColor(QStringLiteral("#888888")));
        QVERIFY(html.contains(QStringLiteral("<span style=\"color:#ffffff\">One </span>")));
        QVERIFY(html.contains(QStringLiteral("<span style=\"color:#888888\">two</span>")));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiLyrics test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uilyrics.moc"
