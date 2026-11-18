// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"

#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using Araeplay::MpvPlayer;
using Araeplay::PlaybackState;

// These tests start a real mpv core with the null audio output. The null output plays in real time.
class TestMpvPlayer : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 10000;

    std::unique_ptr<MpvPlayer> makePlayer()
    {
        auto player = std::make_unique<MpvPlayer>();
        QString error;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        if (!player->initialize(options, &error)) {
            QTest::qFail(qPrintable(error), __FILE__, __LINE__);
            return nullptr;
        }
        return player;
    }

    QTemporaryDir m_dir;
    QString m_track;
    QString m_shortTrack;

private Q_SLOTS:
    void initTestCase()
    {
        // mpv needs the numeric locale "C".
        std::setlocale(LC_NUMERIC, "C");
        QVERIFY(m_dir.isValid());
        m_track = m_dir.filePath(QStringLiteral("long.wav"));
        m_shortTrack = m_dir.filePath(QStringLiteral("short.wav"));
        QVERIFY(Araeplay::writeClickTrack(m_track, 30));
        QVERIFY(Araeplay::writeClickTrack(m_shortTrack, 2));
    }

    void startsStopped()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QCOMPARE(player->state(), PlaybackState::Stopped);
        QVERIFY(!player->audioPts().has_value());
    }

    void loadsAndPlays()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(player->duration().has_value(), waitMs);
        QVERIFY(qAbs(*player->duration() - 30.0) < 0.01);
    }

    void loadsHeldPaused()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track, true);
        QVERIFY(loaded.wait(waitMs));
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Paused, waitMs);
    }

    void seeksExactly()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track, true);
        QVERIFY(loaded.wait(waitMs));

        QSignalSpy restarted(player.get(), &MpvPlayer::playbackRestarted);
        player->seek(12.345);
        QVERIFY(restarted.wait(waitMs));
        const auto position = player->timePos();
        QVERIFY(position.has_value());
        QVERIFY2(qAbs(*position - 12.345) < 0.01, qPrintable(QString::number(*position)));
    }

    void pauseStopsPosition()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        QTest::qWait(300);

        player->setPaused(true);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Paused, waitMs);
        const auto before = player->audioPts();
        QTest::qWait(400);
        const auto after = player->audioPts();
        QVERIFY(before && after);
        QVERIFY(qAbs(*after - *before) < 0.02);

        player->setPaused(false);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Playing, waitMs);
    }

    void speedStaysForTheNextFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        player->setSpeed(1.5);
        QTRY_COMPARE_WITH_TIMEOUT(player->speed().value_or(0), 1.5, waitMs);
        loaded.clear();
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        QCOMPARE(player->speed().value_or(0), 1.5);
    }

    void speedAcceptsTheLimitsOfTheApp()
    {
        auto player = makePlayer();
        QVERIFY(player);
        for (const double speed : {0.25, 0.05 + 0.2, 4.0, 1.0}) {
            player->setSpeed(speed);
            QTRY_COMPARE_WITH_TIMEOUT(player->speed().value_or(0), speed, waitMs);
        }
    }

    void pitchCorrectionIsOnAndCanChange()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QCOMPARE(player->pitchCorrection().value_or(false), true);
        player->setPitchCorrection(false);
        QTRY_COMPARE_WITH_TIMEOUT(player->pitchCorrection().value_or(true), false, waitMs);
        player->setPitchCorrection(true);
        QTRY_COMPARE_WITH_TIMEOUT(player->pitchCorrection().value_or(false), true, waitMs);
    }

    void speedChangesRate()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        player->setSpeed(2.0);
        QTest::qWait(300);
        QCOMPARE(player->speed().value_or(0), 2.0);

        QElapsedTimer timer;
        const auto start = player->audioPts();
        timer.start();
        QTest::qWait(1000);
        const auto end = player->audioPts();
        const double wall = timer.nsecsElapsed() / 1e9;
        QVERIFY(start && end);
        const double rate = (*end - *start) / wall;
        QVERIFY2(rate > 1.9 && rate < 2.1, qPrintable(QString::number(rate)));
    }

    void reportsEndOfFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        player->load(m_shortTrack);
        QVERIFY(ended.wait(waitMs));
        QCOMPARE(ended.first().first().value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::EndOfFile);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
    }

    void reportsMissingFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy errors(player.get(), &MpvPlayer::errorOccurred);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        player->load(m_dir.filePath(QStringLiteral("missing.wav")));
        QVERIFY(ended.wait(waitMs));
        QCOMPARE(ended.first().first().value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::Error);
        QVERIFY(!errors.isEmpty());
        QCOMPARE(player->state(), PlaybackState::Stopped);
    }

    void playsTheNextFileWithoutStopping()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QList<PlaybackState> states;
        connect(player.get(), &MpvPlayer::stateChanged, this, [&states](PlaybackState state) {
            states.append(state);
        });
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_shortTrack);
        player->setNext(m_shortTrack, QStringLiteral("second"));
        QVERIFY(player->hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        // The first file ended and mpv went on at once. No stop and no new load show between the files.
        QCOMPARE(ended.count(), 1);
        QCOMPARE(ended.first().at(0).value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::EndOfFile);
        QCOMPARE(ended.first().at(1).toBool(), true);
        QCOMPARE(ended.first().at(2).toString(), QStringLiteral("second"));
        QVERIFY(!player->hasNext());
        QCOMPARE(states, (QList<PlaybackState>{PlaybackState::Loading, PlaybackState::Playing}));
        // The last file ends. Nothing follows.
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 2, waitMs);
        QCOMPARE(ended.last().at(1).toBool(), false);
        QVERIFY(ended.last().at(2).toString().isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
    }

    void removesTheNextFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_shortTrack);
        player->setNext(m_shortTrack);
        player->setNext(QString());
        QVERIFY(!player->hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(1).toBool(), false);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
        QCOMPARE(loaded.count(), 1);
    }

    void replacesTheNextFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_shortTrack);
        player->setNext(m_dir.filePath(QStringLiteral("missing.wav")), QStringLiteral("first"));
        player->setNext(m_shortTrack, QStringLiteral("second"));
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        QCOMPARE(ended.count(), 1);
        QCOMPARE(ended.first().at(2).toString(), QStringLiteral("second"));
    }

    void aMissingNextFileEndsWithAnError()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        QSignalSpy errors(player.get(), &MpvPlayer::errorOccurred);
        player->load(m_shortTrack);
        player->setNext(m_dir.filePath(QStringLiteral("missing.wav")));
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 2, waitMs);
        QCOMPARE(ended.at(0).at(1).toBool(), true);
        QCOMPARE(ended.at(1).at(0).value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::Error);
        QCOMPARE(ended.at(1).at(1).toBool(), false);
        QVERIFY(!errors.isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
    }

    void aLoadDropsTheNextFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QSignalSpy ended(player.get(), &MpvPlayer::fileEnded);
        QSignalSpy loaded(player.get(), &MpvPlayer::fileLoaded);
        player->load(m_track);
        QVERIFY(loaded.wait(waitMs));
        player->setNext(m_shortTrack);
        player->load(m_shortTrack);
        QVERIFY(!player->hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(ended.count() >= 2, waitMs);
        QCOMPARE(ended.at(0).at(0).value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::Stopped);
        QCOMPARE(ended.at(1).at(1).toBool(), false);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
    }

    void reportsTheStreamInformation()
    {
        auto player = makePlayer();
        QVERIFY(player);
        QVERIFY(player->streamInfo().isEmpty());
        QSignalSpy changed(player.get(), &MpvPlayer::streamInfoChanged);
        player->load(m_track);
        // The click track is 16 bit mono PCM at 8000 Hz: 128 kbit/s.
        QTRY_VERIFY_WITH_TIMEOUT(player->streamInfo().bitRate > 0 && player->streamInfo().channels > 0, waitMs);
        const Araeplay::StreamInfo info = player->streamInfo();
        QCOMPARE(info.codec, QStringLiteral("pcm_s16le"));
        QCOMPARE(info.sampleRate, 8000);
        QCOMPARE(info.channels, 1);
        QCOMPARE(info.bitRateKbps(), 128);
        QVERIFY(!changed.isEmpty());
        QCOMPARE(changed.last().at(0).value<Araeplay::StreamInfo>(), info);
        // A constant bit rate gives no more reports once the values are known.
        const qsizetype count = changed.count();
        QTest::qWait(1500);
        QCOMPARE(changed.count(), count);
    }

    void removesTheStreamInformationAtOnceOnLoadAndStop()
    {
        auto player = makePlayer();
        QVERIFY(player);
        player->load(m_track);
        QTRY_VERIFY_WITH_TIMEOUT(player->streamInfo().bitRate > 0, waitMs);
        QSignalSpy changed(player.get(), &MpvPlayer::streamInfoChanged);
        player->load(m_shortTrack);
        QVERIFY(player->streamInfo().isEmpty()); // Before mpv starts the new file.
        QCOMPARE(changed.count(), 1);
        // The new file has the same codec, rate, and channels. The information must be complete again.
        QTRY_VERIFY_WITH_TIMEOUT(player->streamInfo().bitRate > 0 && player->streamInfo().channels == 1 && player->streamInfo().sampleRate == 8000
                                     && player->streamInfo().codec == QStringLiteral("pcm_s16le"),
                                 waitMs);
        player->stop();
        QVERIFY(player->streamInfo().isEmpty());
        // A late report of the old file does not come back.
        QTest::qWait(500);
        QVERIFY(player->streamInfo().isEmpty());
    }

    void removesTheStreamInformationAtTheEndOfTheLastFile()
    {
        auto player = makePlayer();
        QVERIFY(player);
        player->load(m_shortTrack);
        QTRY_VERIFY_WITH_TIMEOUT(player->streamInfo().bitRate > 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(player->state(), PlaybackState::Stopped, waitMs);
        QVERIFY(player->streamInfo().isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestMpvPlayer)
#include "tst_mpvplayer.moc"
