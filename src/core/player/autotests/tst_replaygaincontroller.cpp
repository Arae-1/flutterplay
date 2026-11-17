// SPDX-License-Identifier: GPL-3.0-or-later
// ReplayGain in the controller with a real mpv core on the null audio output, which runs in real time.
// The tests read the gain that mpv applies to the file that plays (MpvPlayer::appliedGain()). That value is what the controller
// told mpv. That mpv turns the value into the right level, also at the switch to the next file, is the subject of tst_replaygain.
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "wavsupport.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;
using Mode = ReplayGainSettings::Mode;

class TestReplayGainController : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 20000;
    static constexpr double songSeconds = 2.0;

    QTemporaryDir m_dir;

    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        std::unique_ptr<QSignalSpy> loaded; ///< One signal for each file that mpv has loaded.
    };

    static Song song(const QString &id, const QString &albumId, double trackGain, double albumGain)
    {
        Song result;
        result.id = id;
        result.title = id;
        result.albumId = albumId;
        result.durationMs = static_cast<qint64>(songSeconds * 1000.0);
        result.replayGainTrackGain = trackGain;
        result.replayGainAlbumGain = albumGain;
        return result;
    }

    std::unique_ptr<Fixture> makeFixture(Mode mode, const QList<Song> &songs)
    {
        auto fixture = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!fixture->player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        fixture->controller = std::make_unique<PlaybackController>(&fixture->player, &fixture->queue);
        fixture->controller->setStreamUrlProvider([this](const Song &song) {
            return m_dir.filePath(song.id + QStringLiteral(".wav"));
        });
        fixture->loaded = std::make_unique<QSignalSpy>(&fixture->player, &MpvPlayer::fileLoaded);
        ReplayGainSettings settings;
        settings.mode = mode;
        settings.preventClipping = false;
        fixture->controller->setReplayGain(settings);
        fixture->queue.append(songs);
        return fixture;
    }

    /// Start the first song and wait until mpv has loaded it.
    bool start(Fixture &f)
    {
        f.controller->play();
        return QTest::qWaitFor([&f]() {
            return f.loaded->size() >= 1;
        }, waitMs);
    }

    /// Wait until mpv has gone on with the next song and loaded it.
    static bool waitForFile(Fixture &f, int number)
    {
        return QTest::qWaitFor([&f, number]() {
            return f.loaded->size() >= number;
        }, waitMs);
    }

    static void setMode(Fixture &f, Mode mode)
    {
        ReplayGainSettings settings = f.controller->replayGain();
        settings.mode = mode;
        f.controller->setReplayGain(settings);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            Wav::writeSine(m_dir.filePath(id + QStringLiteral(".wav")), 1000.0, songSeconds, 0.25, 44100);
        }
    }

    void eachSongPlaysWithItsOwnGain()
    {
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), -2.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), -8.0, 0.0)});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -2.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -8.0);
    }

    void offGivesNoGain()
    {
        auto f = makeFixture(Mode::Off, {song(QStringLiteral("a"), QStringLiteral("x"), -2.0, -3.0), song(QStringLiteral("b"), QStringLiteral("x"), -8.0, -9.0)});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
    }

    void aChangeOfTheModeReachesTheNextSongBeforeItStarts()
    {
        // Track mode: both songs have 0 dB. Album mode: the second song has -6 dB.
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), 0.0, -6.0)});
        QVERIFY(start(*f));
        setMode(*f, Mode::Album);
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -6.0);
    }

    void aChangeOfTheModeReachesTheSongThatPlays()
    {
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, -6.0), song(QStringLiteral("b"), QStringLiteral("x"), 0.0, 0.0)});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
        setMode(*f, Mode::Album);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.appliedGain().value_or(99.0), -6.0, waitMs);
        // The change is live. The song does not load again.
        QCOMPARE(f->loaded->size(), 1);
        setMode(*f, Mode::Off);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.appliedGain().value_or(99.0), 0.0, waitMs);
    }

    void thePreampReachesTheSongThatPlaysAndTheNextSong()
    {
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), -6.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), -4.0, 0.0)});
        QVERIFY(start(*f));
        ReplayGainSettings settings = f->controller->replayGain();
        settings.preampDb = 3.0;
        f->controller->setReplayGain(settings);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.appliedGain().value_or(99.0), -3.0, waitMs);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -1.0);
    }

    void aSongWithoutDataGetsTheFallbackGain()
    {
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), -6.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), std::nan(""), std::nan(""))});
        ReplayGainSettings settings = f->controller->replayGain();
        settings.fallbackDb = -5.0;
        settings.preampDb = 3.0;
        f->controller->setReplayGain(settings);
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -3.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -5.0);
    }

    void autoModeUsesTheAlbumGainInTheOrderOfTheAlbum()
    {
        auto f = makeFixture(Mode::Auto, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, -1.0), song(QStringLiteral("b"), QStringLiteral("x"), 0.0, -6.0)});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -1.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -6.0);
    }

    void autoModeUsesTheTrackGainForASongThatIsAloneInItsAlbum()
    {
        auto f = makeFixture(Mode::Auto, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, -1.0), song(QStringLiteral("b"), QStringLiteral("y"), -2.0, -6.0)});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -2.0);
    }

    void shuffleDuringThePrefetchChangesTheGainOfTheNextSong()
    {
        auto f = makeFixture(Mode::Auto, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), -2.0, -6.0)});
        QVERIFY(start(*f));
        // The second song is the next song in both orders. With the shuffle on, the queue does not play the album in order.
        f->queue.setShuffle(true);
        QCOMPARE(f->queue.nextIndex(), 1);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -2.0);
    }

    void aSongInsertedAsNextReplacesTheLoadedNextSong()
    {
        // "a" and "b" are in one album, so the loaded next song "b" has its album gain of -6 dB. The song "c" is from another album,
        // has the track gain -4 dB, and goes between them. Then "b" follows "c" and is not in the order of its album any more,
        // so it plays with its track gain of -1 dB.
        auto f = makeFixture(Mode::Auto, {song(QStringLiteral("a"), QStringLiteral("x"), 0.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), -1.0, -6.0)});
        QVERIFY(start(*f));
        f->queue.playNext({song(QStringLiteral("c"), QStringLiteral("y"), -4.0, 0.0)});
        QCOMPARE(f->queue.count(), 3);
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -4.0);
        QVERIFY(waitForFile(*f, 3));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -1.0);
    }

    void newDataOfTheSongThatPlaysReachesTheGainWithoutALoad()
    {
        // A song of a group has no gain values at first. The values come later with updateSong().
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), std::nan(""), std::nan("")), song(QStringLiteral("b"), QStringLiteral("x"), std::nan(""), std::nan(""))});
        QVERIFY(start(*f));
        QCOMPARE(f->player.appliedGain().value_or(99.0), 0.0);
        f->queue.updateSong(QStringLiteral("a"), [](Song &changed) {
            changed.replayGainTrackGain = -5.0;
        });
        QTRY_COMPARE_WITH_TIMEOUT(f->player.appliedGain().value_or(99.0), -5.0, waitMs);
        // The same song goes on. It does not load again.
        QCOMPARE(f->loaded->size(), 1);
        // The data of the next song reaches the next file before it starts.
        f->queue.updateSong(QStringLiteral("b"), [](Song &changed) {
            changed.replayGainTrackGain = -7.0;
        });
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -7.0);
    }

    void aJumpOfTheUserLoadsTheSongWithItsGain()
    {
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), -2.0, 0.0), song(QStringLiteral("b"), QStringLiteral("x"), -8.0, 0.0)});
        QVERIFY(start(*f));
        f->controller->next();
        QVERIFY(waitForFile(*f, 2));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -8.0);
        f->controller->previous(); // The song has played for less than 3 s, so this goes to the previous song.
        QVERIFY(waitForFile(*f, 3));
        QCOMPARE(f->player.appliedGain().value_or(99.0), -2.0);
    }

    void aSongThatEndsTheQueueNeedsNoNextGain()
    {
        // The last song has no next file. A change of the options then must not start a next file.
        auto f = makeFixture(Mode::Track, {song(QStringLiteral("a"), QStringLiteral("x"), -2.0, 0.0)});
        QVERIFY(start(*f));
        QVERIFY(!f->player.hasNext());
        setMode(*f, Mode::Album);
        QVERIFY(!f->player.hasNext());
    }
};

QTEST_GUILESS_MAIN(TestReplayGainController)
#include "tst_replaygaincontroller.moc"
