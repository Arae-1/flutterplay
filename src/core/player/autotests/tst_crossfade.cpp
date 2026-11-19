// SPDX-License-Identifier: GPL-3.0-or-later
// Crossfade playback of the controller with two real mpv cores on the null audio output.
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;

class TestCrossfade : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 20000;
    static constexpr qint64 longSongMs = 6000;
    static constexpr qint64 shortSongMs = 2000;

    QTemporaryDir m_dir;
    QHash<QString, QString> m_files;

    struct Fixture {
        MpvPlayer primary;
        MpvPlayer secondary;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
    };

    static Song song(const QString &id, qint64 durationMs = longSongMs, double trackGainDb = 0.0)
    {
        Song result;
        result.id = id;
        result.title = id;
        result.durationMs = durationMs;
        result.replayGainTrackGain = trackGainDb;
        return result;
    }

    static QList<Song> songs(const QStringList &ids, qint64 durationMs = longSongMs)
    {
        QList<Song> result;
        for (const QString &id : ids) {
            result.append(song(id, durationMs));
        }
        return result;
    }

    void addTrack(const QString &id, int seconds)
    {
        const QString path = m_dir.filePath(id + QStringLiteral(".wav"));
        QString error;
        if (!writeClickTrack(path, seconds, &error)) {
            qFatal("%s", qPrintable(error));
        }
        m_files.insert(id, path);
    }

    std::unique_ptr<Fixture> makeFixture(bool installSecondary = true)
    {
        auto f = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!f->primary.initialize(options, &error) || !f->secondary.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        f->controller = std::make_unique<PlaybackController>(&f->primary, &f->queue);
        if (installSecondary) {
            f->controller->setSecondaryPlayer(&f->secondary);
        }
        f->controller->setStreamUrlProvider([this](const Song &s) {
            return m_files.value(s.id, m_dir.filePath(s.id + QStringLiteral(".wav")));
        });
        return f;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        QVERIFY(m_dir.isValid());
        addTrack(QStringLiteral("l1"), 6);
        addTrack(QStringLiteral("l2"), 6);
        addTrack(QStringLiteral("l3"), 6);
        addTrack(QStringLiteral("s1"), 2);
        addTrack(QStringLiteral("s2"), 2);
    }

    void clampsCrossfadeSeconds()
    {
        auto f = makeFixture();
        QSignalSpy spy(f->controller.get(), &PlaybackController::crossfadeSecondsChanged);
        QCOMPARE(f->controller->crossfadeSeconds(), 0);

        f->controller->setCrossfadeSeconds(-4);
        QCOMPARE(f->controller->crossfadeSeconds(), 0);
        QCOMPARE(spy.count(), 0);

        f->controller->setCrossfadeSeconds(5);
        QCOMPARE(f->controller->crossfadeSeconds(), 5);
        QCOMPARE(spy.count(), 1);

        f->controller->setCrossfadeSeconds(99);
        QCOMPARE(f->controller->crossfadeSeconds(), PlaybackController::kMaxCrossfadeSeconds);
        QCOMPARE(spy.count(), 2);

        f->controller->setCrossfadeSeconds(12);
        QCOMPARE(spy.count(), 2);
    }

    void offUsesGaplessAndKeepsPrimaryActive()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(0);
        f->queue.append(songs({QStringLiteral("s1"), QStringLiteral("s2")}, shortSongMs));
        f->controller->play();
        QVERIFY(f->primary.hasNext());
        QCOMPARE(f->controller->activePlayer(), &f->primary);

        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QCOMPARE(f->controller->activePlayer(), &f->primary);
        QCOMPARE(f->secondary.state(), PlaybackState::Stopped);
    }

    void swapsDecksRampsVolumesAndPreservesSettings()
    {
        auto f = makeFixture();
        ReplayGainSettings rg;
        rg.mode = ReplayGainSettings::Mode::Track;
        rg.preventClipping = false;
        f->controller->setReplayGain(rg);
        f->controller->setCrossfadeSeconds(2);
        f->controller->setVolume(80);
        f->controller->setSpeed(1.25);
        f->controller->setPitchCorrection(false);

        f->queue.append({song(QStringLiteral("l1"), longSongMs, -3.0), song(QStringLiteral("l2"), longSongMs, 2.5), song(QStringLiteral("l3"), longSongMs, -1.0)});

        QStringList events;
        connect(f->controller.get(), &PlaybackController::playEnded, this, [&events]() {
            events.append(QStringLiteral("ended"));
        });
        connect(f->controller.get(), &PlaybackController::playBegan, this, [&events](const Song &s) {
            events.append(QStringLiteral("began:") + s.id);
        });
        QSignalSpy activeSpy(f->controller.get(), &PlaybackController::activePlayerChanged);

        f->controller->play();
        QCOMPARE(f->controller->activePlayer(), &f->primary);
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Playing, waitMs);
        // Crossfade disables gapless prefetch on the active deck.
        QVERIFY(!f->primary.hasNext());

        // Wait for swap from primary to secondary.
        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QCOMPARE(activeSpy.count(), 1);
        QVERIFY(f->controller->isPlaying());
        QVERIFY(!f->secondary.hasNext());
        QCOMPARE(events, (QStringList{QStringLiteral("began:l1"), QStringLiteral("ended"), QStringLiteral("began:l2")}));

        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);
        QVERIFY(qAbs(f->secondary.speed().value_or(0.0) - 1.25) < 0.02);
        QCOMPARE(f->secondary.pitchCorrection(), std::optional<bool>(false));
        QCOMPARE(f->secondary.muted(), std::optional<bool>(false));
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.appliedGain().value_or(0.0) - 2.5) < 0.1, waitMs);

        // Wait for crossfade ramp completion: outgoing stops and incoming reaches target volume.
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->primary.volume().value_or(-1.0) <= 0.1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 80.0) < 0.5, waitMs);

        // Second crossfade swaps back from secondary to primary.
        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->primary, waitMs);
        QCOMPARE(f->queue.currentIndex(), 2);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Stopped, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->primary.volume().value_or(0.0) - 80.0) < 0.5, waitMs);
    }

    void shortSongFallsBackToGapless()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        // s1 is 2000 ms, which is not strictly greater than crossfadeMs * 2 (4000 ms).
        f->queue.append({song(QStringLiteral("s1"), shortSongMs), song(QStringLiteral("s2"), shortSongMs)});
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Playing, waitMs);
        QVERIFY(f->primary.hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QCOMPARE(f->controller->activePlayer(), &f->primary);
        QCOMPARE(f->secondary.state(), PlaybackState::Stopped);
    }

    void disabledInExternalSequencingStopAfterCurrentAndRepeatOne()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));

        // StopAfterCurrent keeps crossfade off and stops at end of song.
        f->queue.modes()->setStopAfterCurrent(true);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Playing, waitMs);
        QVERIFY(!f->primary.hasNext());
        QTest::qWait(4500);
        QCOMPARE(f->controller->activePlayer(), &f->primary);

        // RepeatOne uses gapless prefetch instead of crossfade.
        f->queue.modes()->setStopAfterCurrent(false);
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        QVERIFY(f->primary.hasNext());
        f->controller->stop();

        // External sequencing uses gapless prefetch instead of crossfade.
        f->queue.setRepeat(PlayQueueModel::RepeatOff);
        f->controller->setExternalSequencing(true);
        f->controller->setUpcoming(song(QStringLiteral("l2"), longSongMs));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Playing, waitMs);
        QVERIFY(f->primary.hasNext());
    }

    void pauseAndResumeFreezeAndContinueCrossfade()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        f->controller->setVolume(80);
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));
        f->controller->play();

        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);
        QTest::qWait(400);

        f->controller->pause();
        QVERIFY(!f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Paused, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Paused, waitMs);
        const double pausedInVol = f->secondary.volume().value_or(-1.0);
        QVERIFY(pausedInVol > 0.0 && pausedInVol < 79.0);

        // Staying paused must not advance the ramp or stop outgoing.
        QTest::qWait(500);
        QCOMPARE(f->primary.state(), PlaybackState::Paused);
        QVERIFY(qAbs(f->secondary.volume().value_or(-1.0) - pausedInVol) < 0.5);

        f->controller->play();
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 80.0) < 0.5, waitMs);
    }

    void transportInterruptionsAbortCrossfadeCleanly()
    {
        // Seek during crossfade.
        {
            auto f = makeFixture();
            f->controller->setCrossfadeSeconds(2);
            f->controller->setVolume(90);
            f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));
            f->controller->play();
            QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
            QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);

            f->controller->seek(2000);
            QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 90.0) < 0.5, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 1900, waitMs);
        }

        // Next during crossfade.
        {
            auto f = makeFixture();
            f->controller->setCrossfadeSeconds(2);
            f->controller->setVolume(75);
            f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2"), QStringLiteral("l3")}, longSongMs));
            f->controller->play();
            QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);

            f->controller->next();
            QCOMPARE(f->queue.currentIndex(), 2);
            QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
            QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 75.0) < 0.5, waitMs);
        }

        // Stop during crossfade.
        {
            auto f = makeFixture();
            f->controller->setCrossfadeSeconds(2);
            f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));
            f->controller->play();
            QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);

            f->controller->stop();
            QVERIFY(!f->controller->isPlaying());
            QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
            QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Stopped, waitMs);
        }

        // playIndex and playSongs during crossfade.
        {
            auto f = makeFixture();
            f->controller->setCrossfadeSeconds(2);
            f->controller->setVolume(70);
            f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2"), QStringLiteral("l3")}, longSongMs));
            f->controller->play();
            QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);

            f->controller->playIndex(0);
            QCOMPARE(f->queue.currentIndex(), 0);
            QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 70.0) < 0.5, waitMs);

            f->controller->playSongs(songs({QStringLiteral("l2"), QStringLiteral("l3")}, longSongMs), 0);
            QCOMPARE(f->queue.currentIndex(), 0);
            QCOMPARE(f->queue.currentSong().id, QStringLiteral("l2"));
            QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 70.0) < 0.5, waitMs);
        }
    }

    void livePropertyAndSettingChangesDuringCrossfade()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        f->controller->setVolume(80);
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));
        f->controller->play();

        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);

        f->controller->setVolume(50);
        f->controller->setMuted(true);
        f->controller->setSpeed(1.5);
        f->controller->setPitchCorrection(false);

        QTRY_COMPARE_WITH_TIMEOUT(f->primary.muted(), std::optional<bool>(true), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.muted(), std::optional<bool>(true), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.speed().value_or(0.0) - 1.5) < 0.02, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.pitchCorrection(), std::optional<bool>(false), waitMs);

        f->controller->setMuted(false);
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.muted(), std::optional<bool>(false), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 50.0) < 0.5, waitMs);
    }

    void crossfadeSecondsChangedMidSongAndMidCrossfade()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2"), QStringLiteral("l3")}, longSongMs));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Playing, waitMs);
        QVERIFY(f->primary.hasNext());

        // Enabling crossfade mid-song cancels gapless prefetch and crossfades into l2.
        f->controller->setCrossfadeSeconds(2);
        QVERIFY(!f->primary.hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);

        // Turning crossfade off mid-crossfade immediately completes the swap and restores gapless prefetch.
        f->controller->setCrossfadeSeconds(0);
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 100.0) < 0.5, waitMs);
        QVERIFY(f->secondary.hasNext());
    }

    void failedIncomingLoadAbortsCrossfadeAndSkipsToNext()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        f->controller->setVolume(85);
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("missing"), QStringLiteral("l3")}, longSongMs));
        QSignalSpy errors(f->controller.get(), &PlaybackController::errorOccurred);
        f->controller->play();

        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QVERIFY(!errors.isEmpty());
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->secondary.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 85.0) < 0.5, waitMs);
    }

    void volumeScaleAppliesAcrossCrossfade()
    {
        auto f = makeFixture();
        f->controller->setCrossfadeSeconds(2);
        f->controller->setVolume(80);
        f->controller->setVolumeScale(0.5);
        f->queue.append(songs({QStringLiteral("l1"), QStringLiteral("l2")}, longSongMs));
        f->controller->play();

        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->primary.volume().value_or(0.0) - 40.0) < 0.5, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->controller->activePlayer(), &f->secondary, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->primary.state(), PlaybackState::Stopped, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 40.0) < 0.5, waitMs);
        QCOMPARE(f->controller->volume(), 80);

        f->controller->setVolumeScale(1.0);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->secondary.volume().value_or(0.0) - 80.0) < 0.5, waitMs);
    }
};

QTEST_GUILESS_MAIN(TestCrossfade)
#include "tst_crossfade.moc"
