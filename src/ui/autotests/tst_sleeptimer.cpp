// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_sleeptimer.cpp to the Rust QObject SleepTimer (crate flutterplay_desktop, module sleep_timer).
// The core runs on the fake server, as in the application. The case names are the names of tst_sleeptimer.cpp.
//
// The clock of the timer is the fake clock of the test platform (scrobble_clock_fake, scrobble_clock_advance). The timer counts
// the fake time, so the cases move the time with scrobble_clock_advance. The scripted audio player does not run the audio: the test
// ends a song with scripted_finish_song.
//
// DIFFERENCES FROM tst_sleeptimer.cpp (see the report of the slice):
//  - The core starts a timer in whole minutes (StartSleepTimer). The C++ cases with a length in milliseconds use one minute and the
//    fake clock. The 45 second check of initialStateAndTextFormatting moves the fake clock in the same way.
//  - The fade lasts the product length (5 s). The fade test moves the fake clock to the start of the fade.
//  - The Rust object changes when the core answers, so the checks wait (QTRY) where the C++ test checks at once.
//  - The volume sink is the output volume log of the scripted player (volume_log). The C++ volumeScale property does not exist
//    in the Rust controller, so the check of the volume scale reads the output volume.
//  - groupAvailabilityRespectsInGroupAndCanControl: the host of the second part is a device of the C++ group code (CppDevice), because the
//    Rust objects have one core in the process. The first part (the device hosts) has no peer. The checks wait for the core (QTRY).
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "ui/autotests/groupdevice.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/sleep_timer.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
/// The time of a check that waits for the core to move the timer (the core ticks at least once a second).
constexpr int tickMs = 5'000;

using SleepMode = Rust::SleepTimer::SleepTimerMode;
using QueueRepeatMode = Rust::PlayQueueModel::PlayQueueModelRepeatMode;

Song song(const QString &id, const QString &albumId = QStringLiteral("al0-0"))
{
    Song result;
    result.id = id;
    result.title = id;
    result.albumId = albumId;
    result.durationMs = 200'000;
    return result;
}

/// The output volume of the player after each change, in percent. The player keeps the volume as a float, so the values are
/// rounded to 1/1000 percent.
QList<double> volumes()
{
    QList<double> result;
    for (const double volume : volume_log()) {
        result.append(std::round(volume * 1000.0) / 1000.0);
    }
    return result;
}
} // namespace

class TestSleepTimerRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::SleepTimer> timer;
    };

    /// Make the objects and wait until the backend is ready and its first sync has ended. The fake clock starts at its beginning.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        scrobble_clock_fake(true);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        // The application (QML) takes the updates of the queue and its modes. The test does the same.
        f.playback->getQueue()->followUpdates();
        f.playback->getQueue()->getModes()->followUpdates();
        f.timer = std::make_unique<Rust::SleepTimer>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    /// Play the songs of the list, and wait until the scripted audio plays the first one.
    static void playList(Fixture &f, const QList<Song> &songs)
    {
        QVariantList variants;
        for (const Song &item : songs) {
            variants.append(QVariant::fromValue(item));
        }
        f.playback->playSongList(variants);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
    }

    /// Move the fake clock to the start of the fade (the last 5 seconds of the timer of one minute).
    static void advanceToFade()
    {
        scrobble_clock_advance(56'000);
    }

    /// The core must have ended the timer: wait until the object sees the end.
    static void waitFinished(QSignalSpy &finished)
    {
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, tickMs);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C" (the peer device plays with mpv).
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        scrobble_clock_fake(false);
        volume_log_clear();
    }

    void cleanup()
    {
        stop_test_app();
        scrobble_clock_fake(false);
    }

    void initialStateAndTextFormatting()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::SleepTimer &t = *f.timer;
        QCOMPARE(t.modeValue(), SleepMode::Off);
        QVERIFY(!t.property("active").toBool());
        QCOMPARE(t.remainingSecondsValue(), 0);
        QVERIFY(t.remainingTextValue().isEmpty());
        QVERIFY(t.badgeTextValue().isEmpty());
        QVERIFY(t.statusTextValue().isEmpty());
        QVERIFY(!t.property("fading").toBool());
        QVERIFY(t.property("timeAvailable").toBool());
        QVERIFY(t.property("endAvailable").toBool());
        QCOMPARE(t.lastMinutesValue(), 30);

        t.startMinutes(65);
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Time, tickMs);
        QVERIFY(t.property("active").toBool());
        QCOMPARE(t.remainingSecondsValue(), 3900);
        QCOMPARE(t.badgeTextValue(), QStringLiteral("1h05"));
        QCOMPARE(t.remainingTextValue(), QStringLiteral("1:05:00"));
        QVERIFY(t.statusTextValue().contains(t.remainingTextValue()));

        t.startMinutes(2);
        QTRY_COMPARE_WITH_TIMEOUT(t.badgeTextValue(), QStringLiteral("2m"), tickMs);
        QCOMPARE(t.remainingTextValue(), QStringLiteral("2:00"));

        // The C++ case starts 45 seconds. The core starts whole minutes, so the fake clock moves the last 15 seconds of a minute.
        t.startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(t.badgeTextValue(), QStringLiteral("1m"), tickMs);
        QCOMPARE(t.remainingTextValue(), QStringLiteral("1:00"));
        scrobble_clock_advance(15'000);
        QTRY_COMPARE_WITH_TIMEOUT(t.badgeTextValue(), QStringLiteral("45s"), tickMs);
        QCOMPARE(t.remainingTextValue(), QStringLiteral("0:45"));

        t.cancel();
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Off, tickMs);
        QVERIFY(!t.property("active").toBool());
        QCOMPARE(t.remainingSecondsValue(), 0);
        QVERIFY(t.remainingTextValue().isEmpty());
        QVERIFY(t.badgeTextValue().isEmpty());
        QVERIFY(t.statusTextValue().isEmpty());
    }

    void timeModeFadesPausesAndRestoresVolume()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        controllerOf(f).setVolume(80);
        playList(f, {song(QStringLiteral("s0-0-0"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        QSignalSpy fading(f.timer.get(), SIGNAL(fadingChanged()));
        volume_log_clear();
        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        QVERIFY(!f.timer->property("fading").toBool());
        QVERIFY(volumes().isEmpty());

        // The fade lowers the output volume, while the user volume stays 80.
        advanceToFade();
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->property("fading").toBool(), tickMs);
        QCOMPARE(controllerOf(f).volumeValue(), 80);

        // The fade goes on in steps while the time runs out. Each step lowers the output volume.
        for (int step = 0; step < 3; ++step) {
            scrobble_clock_advance(1'000);
            QTest::qWait(150);
        }
        // The time is over: the timer pauses the playback and sets the volume back after the restore delay.
        scrobble_clock_advance(2'000);
        waitFinished(finished);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        QVERIFY(!f.timer->property("active").toBool());
        QVERIFY(!f.timer->property("fading").toBool());
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), tickMs);
        QCOMPARE(controllerOf(f).volumeValue(), 80);
        const QList<double> seen = volumes();
        QVERIFY(seen.size() >= 2);
        QVERIFY(seen.first() < 80.0);

        // The volume stays low during the restore delay, then goes back to 80.
        QTRY_COMPARE_WITH_TIMEOUT(volumes().last(), 80.0, tickMs);
        QVERIFY(fading.count() >= 2);
    }

    void timeModeWhenPausedDoesNotFadeOrStartPlayback()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        volume_log_clear();

        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        scrobble_clock_advance(60'000);
        waitFinished(finished);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        QVERIFY(!f.timer->property("fading").toBool());
        QVERIFY(!controllerOf(f).property("playing").toBool());
        QVERIFY(volumes().isEmpty());
    }

    void playDuringRestoreDelayRestoresVolumeImmediately()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        controllerOf(f).setVolume(60);
        playList(f, {song(QStringLiteral("s0-0-0"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        advanceToFade();
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->property("fading").toBool(), tickMs);
        scrobble_clock_advance(4'000);
        waitFinished(finished);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), tickMs);
        QVERIFY(volumes().last() < 60.0);

        // Start playback before the restore delay passes; the volume must go back at once.
        controllerOf(f).play();
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), tickMs);
        QTRY_COMPARE_WITH_TIMEOUT(volumes().last(), 60.0, tickMs);
    }

    void userStopDuringFadeFinishesAndRestoresVolume()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        controllerOf(f).setVolume(70);
        playList(f, {song(QStringLiteral("s0-0-0"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        advanceToFade();
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->property("fading").toBool(), tickMs);
        QTRY_VERIFY_WITH_TIMEOUT(volumes().last() < 70.0, tickMs);

        controllerOf(f).pause();
        waitFinished(finished);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        QVERIFY(!f.timer->property("fading").toBool());
        QTRY_COMPARE_WITH_TIMEOUT(volumes().last(), 70.0, tickMs);
    }

    void cancelRestoresVolumeAndKeepsPlayback()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        controllerOf(f).setVolume(90);
        playList(f, {song(QStringLiteral("s0-0-0"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        advanceToFade();
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->property("fading").toBool(), tickMs);

        f.timer->cancel();
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);
        QVERIFY(!f.timer->property("active").toBool());
        QVERIFY(!f.timer->property("fading").toBool());
        QCOMPARE(f.timer->remainingSecondsValue(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(volumes().last(), 90.0, tickMs);
        QVERIFY(controllerOf(f).property("playing").toBool());
        QTest::qWait(300);
        QCOMPARE(finished.count(), 0);
        QVERIFY(controllerOf(f).property("playing").toBool());
    }

    void toggleAndLastMinutes()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::SleepTimer &t = *f.timer;
        QSignalSpy lastChanged(&t, SIGNAL(lastMinutesChanged()));

        // Toggle from Off starts lastMinutes (default 30).
        t.toggle();
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Time, tickMs);
        QCOMPARE(t.remainingSecondsValue(), 1800);
        QCOMPARE(lastChanged.count(), 0);

        // Toggle while active cancels the timer.
        t.toggle();
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Off, tickMs);

        // Values clamp to [1, 720] minutes.
        t.startMinutes(0);
        QTRY_COMPARE_WITH_TIMEOUT(t.lastMinutesValue(), 1, tickMs);
        QCOMPARE(lastChanged.count(), 1);
        t.startMinutes(9999);
        QTRY_COMPARE_WITH_TIMEOUT(t.lastMinutesValue(), 720, tickMs);
        QCOMPARE(lastChanged.count(), 2);

        t.startMinutes(15);
        QTRY_COMPARE_WITH_TIMEOUT(t.lastMinutesValue(), 15, tickMs);
        t.cancel();
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Off, tickMs);
        t.toggle();
        QTRY_COMPARE_WITH_TIMEOUT(t.modeValue(), SleepMode::Time, tickMs);
        QCOMPARE(t.remainingSecondsValue(), 900);
    }

    void endOfSongStopsAfterCurrentSongAndClears()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        playList(f, {song(QStringLiteral("s0-0-0")), song(QStringLiteral("s0-0-1"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startAtEnd(SleepMode::EndOfSong);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::EndOfSong, tickMs);
        QVERIFY(f.timer->property("active").toBool());
        QVERIFY(f.timer->remainingTextValue().isEmpty());
        QVERIFY(f.timer->badgeTextValue().isEmpty());
        QVERIFY(!f.timer->statusTextValue().isEmpty());
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool(), tickMs);

        scripted_finish_song();
        waitFinished(finished);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), tickMs);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        QCOMPARE(f.playback->getQueue()->property("currentIndex").toInt(), 1);
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool(), tickMs);
    }

    void endOfAlbumStopsAtLastSongOfAlbum()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        playList(f, {
                        song(QStringLiteral("s0-0-0"), QStringLiteral("al0-0")),
                        song(QStringLiteral("s0-0-1"), QStringLiteral("al0-0")),
                        song(QStringLiteral("s0-1-0"), QStringLiteral("al0-1")),
                    });

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startAtEnd(SleepMode::EndOfAlbum);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::EndOfAlbum, tickMs);
        // Song 0 is not the end of album A, so the stop flag stays false.
        QVERIFY(!f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool());

        // Playback moves to song 1 (last of album A), which arms the stop flag, and stops before song 2.
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(f.playback->getQueue()->property("currentIndex").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool(), tickMs);
        scripted_finish_song();
        waitFinished(finished);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), tickMs);
        QCOMPARE(f.playback->getQueue()->property("currentIndex").toInt(), 2);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
    }

    void endOfQueueStopsAtEndOfQueueEvenWithRepeatAll()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->getQueue()->setRepeat(QueueRepeatMode::RepeatAll);
        playList(f, {
                        song(QStringLiteral("s0-0-0"), QStringLiteral("al0-0")),
                        song(QStringLiteral("s0-1-0"), QStringLiteral("al0-1")),
                    });

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startAtEnd(SleepMode::EndOfQueue);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::EndOfQueue, tickMs);
        QVERIFY(!f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool());

        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(f.playback->getQueue()->property("currentIndex").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getQueue()->getModes()->property("stopAfterCurrent").toBool(), tickMs);
        scripted_finish_song();
        waitFinished(finished);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), tickMs);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
    }

    void stopAfterCurrentInteractionAndQueueRearm()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        Rust::PlaybackModes &modes = *queue.getModes();
        const Song s1 = song(QStringLiteral("s0-0-0"), QStringLiteral("al0-0"));
        const Song s2 = song(QStringLiteral("s0-0-1"), QStringLiteral("al0-0"));
        const Song s3 = song(QStringLiteral("s0-1-0"), QStringLiteral("al0-1"));
        const auto stopFlag = [&modes]() {
            return modes.property("stopAfterCurrent").toBool();
        };
        // The first song plays, so it is the current song. The core plays the song of setCurrentIndex (the C++ queue only moves).
        playList(f, {s1, s2});

        // EndOfQueue on a 2-song queue does not change a user-set stopAfterCurrent when not on the last song.
        modes.setStopAfterCurrent(true);
        QTRY_VERIFY_WITH_TIMEOUT(stopFlag(), tickMs);
        f.timer->startAtEnd(SleepMode::EndOfQueue);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::EndOfQueue, tickMs);
        QTest::qWait(200);
        QVERIFY(stopFlag());
        // Clearing stopAfterCurrent when not armed does not cancel EndOfQueue.
        modes.setStopAfterCurrent(false);
        QTRY_VERIFY_WITH_TIMEOUT(!stopFlag(), tickMs);
        QCOMPARE(f.timer->modeValue(), SleepMode::EndOfQueue);

        // Moving to the last song arms stopAfterCurrent.
        queue.setCurrentIndex(1);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("currentIndex").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(stopFlag(), tickMs);

        // Appending a song disarms stopAfterCurrent.
        f.playback->addSongToQueue(QVariant::fromValue(s3));
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!stopFlag(), tickMs);
        QCOMPARE(f.timer->modeValue(), SleepMode::EndOfQueue);

        // Removing the added song rearms stopAfterCurrent.
        QVERIFY(queue.removeAt(2));
        QTRY_VERIFY_WITH_TIMEOUT(stopFlag(), tickMs);

        // Cancel disarms stopAfterCurrent.
        f.timer->cancel();
        QTRY_VERIFY_WITH_TIMEOUT(!stopFlag(), tickMs);

        // Clearing stopAfterCurrent while armed finishes the timer.
        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        f.timer->startAtEnd(SleepMode::EndOfSong);
        QTRY_VERIFY_WITH_TIMEOUT(stopFlag(), tickMs);
        modes.setStopAfterCurrent(false);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);
        QCOMPARE(finished.count(), 1);

        // EndOfAlbum rearms when a song of the same album is inserted after the current song.
        queue.clear();
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 0, waitMs);
        playList(f, {s1});
        f.timer->startAtEnd(SleepMode::EndOfAlbum);
        QTRY_VERIFY_WITH_TIMEOUT(stopFlag(), tickMs);
        f.playback->addSongToQueue(QVariant::fromValue(s2));
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 2, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!stopFlag(), tickMs);
        QCOMPARE(f.timer->modeValue(), SleepMode::EndOfAlbum);
    }

    void groupAvailabilityRespectsInGroupAndCanControl()
    {
        FakeNavidrome server(1, 1, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::GroupPlayback *group = f.playback->getGroup();

        // PART 1, the device hosts. An end timer ends when the device starts a group.
        f.timer->startAtEnd(SleepMode::EndOfSong);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::EndOfSong, tickMs);
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), Rust::GroupPlayback::GroupPlaybackGroupMode::HostControl));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), waitMs);
        QVERIFY(group->canControlValue());
        QTRY_VERIFY_WITH_TIMEOUT(!f.timer->endAvailableValue(), tickMs);
        QVERIFY(f.timer->timeAvailableValue());
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);
        // End modes do nothing in a group. The Time mode works for the host.
        f.timer->startAtEnd(SleepMode::EndOfQueue);
        QTest::qWait(300);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        f.timer->startMinutes(5);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        group->leave();
        QTRY_VERIFY_WITH_TIMEOUT(!group->inGroupValue(), waitMs);
        f.timer->toggle();
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);

        // PART 2, the device is a member in the mode "host controls". The host is a device of the C++ group code: the Rust objects have
        // one core in the process.
        MemoryCredentialStore hostCredentials;
        CppDevice host(server, hostCredentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Flutterplay::GroupMode::HostControl));
        f.timer->startMinutes(10);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        group->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Guest"));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), 15'000);
        QVERIFY(!group->canControlValue());
        QTRY_VERIFY_WITH_TIMEOUT(!f.timer->timeAvailableValue(), tickMs);
        QVERIFY(!f.timer->endAvailableValue());
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);

        // Calls on a member without control do nothing.
        f.timer->startMinutes(15);
        f.timer->toggle();
        f.timer->startAtEnd(SleepMode::EndOfSong);
        QTest::qWait(300);
        QCOMPARE(f.timer->modeValue(), SleepMode::Off);
        QCOMPARE(f.timer->lastMinutesValue(), 10);

        // Switching the group to Equal gives the member Time control, while endAvailable stays false.
        host.group()->setMode(Flutterplay::GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(group->canControlValue(), 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->timeAvailableValue(), tickMs);
        QVERIFY(!f.timer->endAvailableValue());
        f.timer->startMinutes(5);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);

        // Switching back to the mode "host controls" cancels the timer on the member.
        host.group()->setMode(Flutterplay::GroupMode::HostControl);
        QTRY_VERIFY_WITH_TIMEOUT(!group->canControlValue(), 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.timer->timeAvailableValue(), tickMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Off, tickMs);
    }

    void volumeScaleFadesAndRestoresActiveDeckWithoutVolumeSink()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        controllerOf(f).setVolume(80);
        playList(f, {song(QStringLiteral("s0-0-0"))});

        QSignalSpy finished(f.timer.get(), SIGNAL(finished()));
        volume_log_clear();
        f.timer->startMinutes(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.timer->modeValue(), SleepMode::Time, tickMs);
        advanceToFade();
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->property("fading").toBool(), tickMs);
        QTRY_VERIFY_WITH_TIMEOUT(volumes().last() < 80.0, tickMs);

        scrobble_clock_advance(4'000);
        waitFinished(finished);
        QTRY_COMPARE_WITH_TIMEOUT(volumes().last(), 80.0, tickMs);
        QCOMPARE(controllerOf(f).volumeValue(), 80);
    }

    /// The Rust object has the contract of the C++ class (SleepTimer.json: the properties, the methods, the signals, and the enum).
    void theContractOfSleepTimerStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/SleepTimer.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "SleepTimer.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText =
            QJsonDocument(Testing::dumpContract(Rust::SleepTimer::staticMetaObject, &SleepTimerEnums::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_MAIN(TestSleepTimerRs)
#include "tst_sleeptimer.moc"
