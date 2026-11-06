// SPDX-License-Identifier: GPL-3.0-or-later
// The SyncPlayer that wraps a PlaybackController, with a real mpv core on the null audio output.
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "group/controllersyncplayer.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;

class TestControllerSyncPlayer : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15000;
    QTemporaryDir m_dir;

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
        QVERIFY(writeClickTrack(m_dir.filePath(QStringLiteral("long.wav")), 30));
    }

    void loadSeekPauseAndSpeedReachThePlayer()
    {
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        PlayQueueModel queue;
        PlaybackController controller(&player, &queue);
        controller.setStreamUrlProvider([this](const Song &song) { return m_dir.filePath(song.id + QStringLiteral(".wav")); });
        Song song;
        song.id = QStringLiteral("long");
        song.durationMs = 30000;
        queue.append({song});
        controller.setExternalSequencing(true);
        ControllerSyncPlayer syncPlayer(controller);

        QSignalSpy loaded(&syncPlayer, &SyncPlayer::loaded);
        QSignalSpy restarted(&syncPlayer, &SyncPlayer::restarted);

        // Load paused: the file loads, and no audio runs.
        syncPlayer.load(QString(), true);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(restarted.count(), 1, waitMs);
        QCOMPARE(player.state(), PlaybackState::Paused);
        QVERIFY(!controller.isPlaying());

        // Seek while paused.
        syncPlayer.seek(10.0);
        QTRY_COMPARE_WITH_TIMEOUT(restarted.count(), 2, waitMs);
        QCOMPARE(player.state(), PlaybackState::Paused);

        // Speed and start.
        syncPlayer.setSpeed(1.5);
        syncPlayer.setPaused(false);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QVERIFY(controller.isPlaying());
        QTRY_VERIFY_WITH_TIMEOUT(syncPlayer.audioPts().has_value(), waitMs);
        // The audio position includes the delay of the audio driver, so it can be a little before the seek target.
        QVERIFY(*syncPlayer.audioPts() > 9.5);
        QVERIFY(qAbs(player.speed().value_or(0.0) - 1.5) < 0.001);

        syncPlayer.setPaused(true);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Paused, waitMs);
        QVERIFY(!controller.isPlaying());
    }

    void commandsBypassTheTransportDelegate()
    {
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        PlayQueueModel queue;
        PlaybackController controller(&player, &queue);
        controller.setStreamUrlProvider([this](const Song &song) { return m_dir.filePath(song.id + QStringLiteral(".wav")); });
        Song song;
        song.id = QStringLiteral("long");
        song.durationMs = 30000;
        queue.append({song});
        struct Refuse : TransportDelegate {
            int calls = 0;
            void play() override { ++calls; }
            void pause() override { ++calls; }
            void next() override { ++calls; }
            void previous() override { ++calls; }
            void seek(qint64) override { ++calls; }
            void playIndex(int) override { ++calls; }
            void stop() override { ++calls; }
            void playSongs(const QList<Song> &, int) override { ++calls; }
            void setShuffle(bool) override { ++calls; }
            void setRepeat(PlayQueueModel::RepeatMode) override { ++calls; }
        } refuse;
        controller.setTransportDelegate(&refuse);
        ControllerSyncPlayer syncPlayer(controller);
        QSignalSpy loaded(&syncPlayer, &SyncPlayer::loaded);
        syncPlayer.load(QString(), false);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QVERIFY(controller.isPlaying());
        QCOMPARE(refuse.calls, 0);
    }
};

QTEST_GUILESS_MAIN(TestControllerSyncPlayer)
#include "tst_controllersyncplayer.moc"
