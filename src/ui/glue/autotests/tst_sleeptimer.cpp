// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the sleep timer. The tests use the fake server, local WAV files, and the null audio output.
#include "testing/clicktrack.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"
#include "ui/glue/sleeptimer.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <chrono>
#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;
using namespace std::chrono_literals;

namespace
{
Song makeSong(const QString &id, const QString &albumId = QStringLiteral("al0"))
{
    Song song;
    song.id = id;
    song.title = id;
    song.albumId = albumId;
    song.durationMs = 1000;
    return song;
}
} // namespace

class TestSleepTimer : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QString m_shortTrack;
    QString m_longTrack;
    QByteArray m_longWav;

    struct Fixture {
        Fixture(TestSleepTimer *test, const QString &dataPath, const QString &cachePath, bool localTracks = true)
            : session(dataPath, cachePath, &test->m_credentials)
            , playback(&session)
        {
            playback.setGroupDiscovery(&publisher, &browserBackend);
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            if (localTracks) {
                const QString longTrack = test->m_longTrack;
                const QString shortTrack = test->m_shortTrack;
                playback.controller()->setStreamUrlProvider([longTrack, shortTrack](const Song &song) {
                    return song.durationMs > 2000 ? longTrack : shortTrack;
                });
            }
            timer = std::make_unique<SleepTimer>(&playback);
        }

        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        Playback playback;
        std::unique_ptr<SleepTimer> timer;
    };

    static void connectDevice(Fixture &f, FakeNavidrome &server)
    {
        f.session.start();
        f.session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session.isSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        m_shortTrack = m_audio.filePath(QStringLiteral("short.wav"));
        m_longTrack = m_audio.filePath(QStringLiteral("long.wav"));
        QVERIFY(writeClickTrack(m_shortTrack, 1));
        QVERIFY(writeClickTrack(m_longTrack, 20));
        QFile file(m_longTrack);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_longWav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void initialStateAndTextFormatting()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        SleepTimer &t = *f.timer;
        QCOMPARE(t.mode(), SleepTimer::Off);
        QVERIFY(!t.isActive());
        QCOMPARE(t.remainingSeconds(), 0);
        QVERIFY(t.remainingText().isEmpty());
        QVERIFY(t.badgeText().isEmpty());
        QVERIFY(t.statusText().isEmpty());
        QVERIFY(!t.isFading());
        QVERIFY(t.timeAvailable());
        QVERIFY(t.endAvailable());
        QCOMPARE(t.lastMinutes(), SleepTimer::kDefaultMinutes);

        t.start(std::chrono::seconds(3900));
        QCOMPARE(t.mode(), SleepTimer::Time);
        QVERIFY(t.isActive());
        QVERIFY(t.remainingSeconds() >= 3898 && t.remainingSeconds() <= 3900);
        QCOMPARE(t.badgeText(), QStringLiteral("1h05"));
        QVERIFY(t.remainingText().startsWith(QStringLiteral("1:04:")) || t.remainingText() == QStringLiteral("1:05:00"));
        QVERIFY(t.statusText().contains(t.remainingText()));

        t.start(std::chrono::seconds(90));
        QCOMPARE(t.badgeText(), QStringLiteral("2m"));
        QVERIFY(t.remainingText().startsWith(QStringLiteral("1:")));

        t.start(std::chrono::seconds(45));
        QCOMPARE(t.badgeText(), QStringLiteral("45s"));
        QVERIFY(t.remainingText().startsWith(QStringLiteral("0:")));

        t.cancel();
        QCOMPARE(t.mode(), SleepTimer::Off);
        QVERIFY(!t.isActive());
        QCOMPARE(t.remainingSeconds(), 0);
        QVERIFY(t.remainingText().isEmpty());
        QVERIFY(t.badgeText().isEmpty());
        QVERIFY(t.statusText().isEmpty());
    }

    void timeModeFadesPausesAndRestoresVolume()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        QList<double> volumes;
        f.timer->setVolumeSink([&volumes](double percent) {
            volumes.append(percent);
        });
        f.timer->setFadeDuration(350ms);
        f.playback.controller()->setVolume(80);
        Song s = makeSong(QStringLiteral("s1"));
        s.durationMs = 20'000;
        f.playback.controller()->playSongs({s}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        QSignalSpy fading(f.timer.get(), &SleepTimer::fadingChanged);
        f.timer->start(650ms);
        QCOMPARE(f.timer->mode(), SleepTimer::Time);
        QVERIFY(!f.timer->isFading());
        QVERIFY(volumes.isEmpty());

        // The fade lowers the output volume, while the user volume stays 80.
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->isFading(), 5'000);
        QCOMPARE(f.playback.controller()->volume(), 80);

        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 5'000);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QVERIFY(!f.timer->isActive());
        QVERIFY(!f.timer->isFading());
        QVERIFY(!f.playback.controller()->isPlaying());
        QCOMPARE(f.playback.controller()->volume(), 80);
        QVERIFY(volumes.size() >= 2);
        QVERIFY(volumes.first() < 80.0);
        QVERIFY(volumes.last() < volumes.first());

        // The volume stays low during kRestoreDelay, then goes back to 80.
        QTRY_COMPARE_WITH_TIMEOUT(volumes.last(), 80.0, 5'000);
        QVERIFY(fading.count() >= 2);
    }

    void timeModeWhenPausedDoesNotFadeOrStartPlayback()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        QList<double> volumes;
        f.timer->setVolumeSink([&volumes](double percent) {
            volumes.append(percent);
        });
        f.timer->setFadeDuration(150ms);
        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);

        f.timer->start(250ms);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 5'000);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QVERIFY(!f.timer->isFading());
        QVERIFY(!f.playback.controller()->isPlaying());
        QVERIFY(volumes.isEmpty());
    }

    void playDuringRestoreDelayRestoresVolumeImmediately()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        QList<double> volumes;
        f.timer->setVolumeSink([&volumes](double percent) {
            volumes.append(percent);
        });
        f.timer->setFadeDuration(200ms);
        f.playback.controller()->setVolume(60);
        Song s = makeSong(QStringLiteral("s1"));
        s.durationMs = 20'000;
        f.playback.controller()->playSongs({s}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->start(350ms);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 5'000);
        QVERIFY(!f.playback.controller()->isPlaying());
        QVERIFY(volumes.last() < 60.0);

        // Start playback before kRestoreDelay passes; the volume must go back at once.
        f.playback.controller()->play();
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 5'000);
        QCOMPARE(volumes.last(), 60.0);
    }

    void userStopDuringFadeFinishesAndRestoresVolume()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        QList<double> volumes;
        f.timer->setVolumeSink([&volumes](double percent) {
            volumes.append(percent);
        });
        f.timer->setFadeDuration(500ms);
        f.playback.controller()->setVolume(70);
        Song s = makeSong(QStringLiteral("s1"));
        s.durationMs = 20'000;
        f.playback.controller()->playSongs({s}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->start(650ms);
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->isFading(), 5'000);
        // The first step of the fade can still be at full volume. Wait for a lower step.
        QTRY_VERIFY_WITH_TIMEOUT(!volumes.isEmpty() && volumes.last() < 70.0, 5'000);
        QVERIFY(volumes.last() < 70.0);

        f.playback.controller()->pause();
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 5'000);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QVERIFY(!f.timer->isFading());
        QCOMPARE(volumes.last(), 70.0);
    }

    void cancelRestoresVolumeAndKeepsPlayback()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        QList<double> volumes;
        f.timer->setVolumeSink([&volumes](double percent) {
            volumes.append(percent);
        });
        f.timer->setFadeDuration(500ms);
        f.playback.controller()->setVolume(90);
        Song s = makeSong(QStringLiteral("s1"));
        s.durationMs = 20'000;
        f.playback.controller()->playSongs({s}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->start(650ms);
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->isFading(), 5'000);

        f.timer->cancel();
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QVERIFY(!f.timer->isActive());
        QVERIFY(!f.timer->isFading());
        QCOMPARE(f.timer->remainingSeconds(), 0);
        QCOMPARE(volumes.last(), 90.0);
        QVERIFY(f.playback.controller()->isPlaying());
        QTest::qWait(300);
        QCOMPARE(finished.count(), 0);
        QVERIFY(f.playback.controller()->isPlaying());
    }

    void toggleAndLastMinutes()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        SleepTimer &t = *f.timer;
        QSignalSpy lastChanged(&t, &SleepTimer::lastMinutesChanged);

        // Toggle from Off starts lastMinutes (default 30).
        t.toggle();
        QCOMPARE(t.mode(), SleepTimer::Time);
        QVERIFY(t.remainingSeconds() > 1790 && t.remainingSeconds() <= 1800);
        QCOMPARE(lastChanged.count(), 0);

        // Toggle while active cancels the timer.
        t.toggle();
        QCOMPARE(t.mode(), SleepTimer::Off);

        // Values clamp to [kMinMinutes, kMaxMinutes].
        t.startMinutes(0);
        QCOMPARE(t.lastMinutes(), SleepTimer::kMinMinutes);
        QCOMPARE(lastChanged.count(), 1);
        t.startMinutes(9999);
        QCOMPARE(t.lastMinutes(), SleepTimer::kMaxMinutes);
        QCOMPARE(lastChanged.count(), 2);

        t.startMinutes(15);
        QCOMPARE(t.lastMinutes(), 15);
        t.cancel();
        t.toggle();
        QCOMPARE(t.mode(), SleepTimer::Time);
        QVERIFY(t.remainingSeconds() > 890 && t.remainingSeconds() <= 900);
    }

    void endOfSongStopsAfterCurrentSongAndClears()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        f.playback.controller()->playSongs({makeSong(QStringLiteral("s1")), makeSong(QStringLiteral("s2"))}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->startAtEnd(SleepTimer::EndOfSong);
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfSong);
        QVERIFY(f.timer->isActive());
        QVERIFY(f.timer->remainingText().isEmpty());
        QVERIFY(f.timer->badgeText().isEmpty());
        QVERIFY(!f.timer->statusText().isEmpty());
        QVERIFY(f.playback.queue()->modes()->stopAfterCurrent());

        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), 5'000);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QCOMPARE(f.playback.queue()->currentIndex(), 1);
        QVERIFY(!f.playback.queue()->modes()->stopAfterCurrent());
    }

    void endOfAlbumStopsAtLastSongOfAlbum()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        const QList<Song> songs{
            makeSong(QStringLiteral("a1"), QStringLiteral("albA")),
            makeSong(QStringLiteral("a2"), QStringLiteral("albA")),
            makeSong(QStringLiteral("b1"), QStringLiteral("albB")),
        };
        f.playback.controller()->playSongs(songs, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->startAtEnd(SleepTimer::EndOfAlbum);
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfAlbum);
        // Song 0 is not the end of album A, so the stop flag stays false.
        QVERIFY(!f.playback.queue()->modes()->stopAfterCurrent());

        // Playback moves to song 1 (last of album A), which arms the stop flag, and stops before song 2.
        QTRY_COMPARE_WITH_TIMEOUT(f.playback.queue()->currentIndex(), 1, 10'000);
        QVERIFY(f.playback.queue()->modes()->stopAfterCurrent());
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), 5'000);
        QCOMPARE(f.playback.queue()->currentIndex(), 2);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
    }

    void endOfQueueStopsAtEndOfQueueEvenWithRepeatAll()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        f.playback.queue()->setRepeat(PlayQueueModel::RepeatAll);
        const QList<Song> songs{
            makeSong(QStringLiteral("a1"), QStringLiteral("albA")),
            makeSong(QStringLiteral("b1"), QStringLiteral("albB")),
        };
        f.playback.controller()->playSongs(songs, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->startAtEnd(SleepTimer::EndOfQueue);
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfQueue);
        QVERIFY(!f.playback.queue()->modes()->stopAfterCurrent());

        QTRY_COMPARE_WITH_TIMEOUT(f.playback.queue()->currentIndex(), 1, 10'000);
        QVERIFY(f.playback.queue()->modes()->stopAfterCurrent());
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), 5'000);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
    }

    void stopAfterCurrentInteractionAndQueueRearm()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        PlaybackModes *modes = f.playback.queue()->modes();
        Song s1 = makeSong(QStringLiteral("s1"), QStringLiteral("albA"));
        s1.durationMs = 20'000;
        Song s2 = makeSong(QStringLiteral("s2"), QStringLiteral("albA"));
        s2.durationMs = 20'000;
        Song s3 = makeSong(QStringLiteral("s3"), QStringLiteral("albB"));
        s3.durationMs = 20'000;

        // EndOfQueue on a 2-song queue does not change a user-set stopAfterCurrent when not on the last song.
        f.playback.queue()->append({s1, s2});
        f.playback.queue()->setCurrentIndex(0);
        modes->setStopAfterCurrent(true);
        f.timer->startAtEnd(SleepTimer::EndOfQueue);
        QVERIFY(modes->stopAfterCurrent());
        // Clearing stopAfterCurrent when not armed does not cancel EndOfQueue.
        modes->setStopAfterCurrent(false);
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfQueue);

        // Moving to the last song arms stopAfterCurrent.
        f.playback.queue()->setCurrentIndex(1);
        QVERIFY(modes->stopAfterCurrent());

        // Appending a song disarms stopAfterCurrent.
        f.playback.queue()->append({s3});
        QVERIFY(!modes->stopAfterCurrent());
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfQueue);

        // Removing the added song rearms stopAfterCurrent.
        QVERIFY(f.playback.queue()->removeAt(2));
        QVERIFY(modes->stopAfterCurrent());

        // Cancel disarms stopAfterCurrent.
        f.timer->cancel();
        QVERIFY(!modes->stopAfterCurrent());

        // Clearing stopAfterCurrent while armed finishes the timer.
        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->startAtEnd(SleepTimer::EndOfSong);
        QVERIFY(modes->stopAfterCurrent());
        modes->setStopAfterCurrent(false);
        QCOMPARE(f.timer->mode(), SleepTimer::Off);
        QCOMPARE(finished.count(), 1);

        // EndOfAlbum rearms when a song of the same album is inserted after the current song.
        f.playback.queue()->clear();
        f.playback.queue()->append({s1});
        f.playback.queue()->setCurrentIndex(0);
        f.timer->startAtEnd(SleepTimer::EndOfAlbum);
        QVERIFY(modes->stopAfterCurrent());
        f.playback.queue()->append({s2});
        QVERIFY(!modes->stopAfterCurrent());
        QCOMPARE(f.timer->mode(), SleepTimer::EndOfAlbum);
    }

    void groupAvailabilityRespectsInGroupAndCanControl()
    {
        FakeNavidrome server(1, 1, 3);
        server.streamData = m_longWav;
        QVERIFY(server.start());

        QTemporaryDir hostData;
        QTemporaryDir hostCache;
        QTemporaryDir memberData;
        QTemporaryDir memberCache;
        QVERIFY(hostData.isValid() && hostCache.isValid() && memberData.isValid() && memberCache.isValid());

        Fixture host(this, hostData.path(), hostCache.path(), false);
        Fixture member(this, memberData.path(), memberCache.path(), false);
        connectDevice(host, server);
        connectDevice(member, server);

        // An end timer ends when the device starts a group.
        host.timer->startAtEnd(SleepTimer::EndOfSong);
        QCOMPARE(host.timer->mode(), SleepTimer::EndOfSong);

        QSignalSpy hostAvail(host.timer.get(), &SleepTimer::availabilityChanged);
        QVERIFY(host.playback.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::HostControl));
        QVERIFY(host.playback.group()->inGroup());
        QVERIFY(host.playback.group()->canControl());
        QVERIFY(host.timer->timeAvailable());
        QVERIFY(!host.timer->endAvailable());
        QCOMPARE(host.timer->mode(), SleepTimer::Off);
        QVERIFY(hostAvail.count() >= 1);

        // End modes do nothing in a group; Time mode works for the host.
        host.timer->startAtEnd(SleepTimer::EndOfQueue);
        QCOMPARE(host.timer->mode(), SleepTimer::Off);
        host.timer->startMinutes(5);
        QCOMPARE(host.timer->mode(), SleepTimer::Time);

        // Member in HostControl cannot control the group, so both timeAvailable and endAvailable are false.
        member.timer->startMinutes(10);
        QCOMPARE(member.timer->mode(), SleepTimer::Time);
        QSignalSpy memberAvail(member.timer.get(), &SleepTimer::availabilityChanged);
        member.playback.group()->join(QStringLiteral("127.0.0.1"), host.playback.group()->port(), host.playback.group()->joinKey(), QStringLiteral("Guest"));
        QTRY_VERIFY_WITH_TIMEOUT(member.playback.group()->inGroup(), 15'000);
        QVERIFY(!member.playback.group()->canControl());
        QVERIFY(!member.timer->timeAvailable());
        QVERIFY(!member.timer->endAvailable());
        QCOMPARE(member.timer->mode(), SleepTimer::Off);
        QVERIFY(memberAvail.count() >= 1);

        // Calls on a member without control do nothing.
        member.timer->startMinutes(15);
        QCOMPARE(member.timer->mode(), SleepTimer::Off);
        QCOMPARE(member.timer->lastMinutes(), 10);
        member.timer->toggle();
        QCOMPARE(member.timer->mode(), SleepTimer::Off);
        member.timer->startAtEnd(SleepTimer::EndOfSong);
        QCOMPARE(member.timer->mode(), SleepTimer::Off);

        // Switching the group to Equal gives the member Time control, while endAvailable stays false.
        host.playback.group()->setMode(GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(member.playback.group()->canControl(), 10'000);
        QVERIFY(member.timer->timeAvailable());
        QVERIFY(!member.timer->endAvailable());
        member.timer->startMinutes(5);
        QCOMPARE(member.timer->mode(), SleepTimer::Time);

        // Switching back to HostControl cancels the timer on the member.
        host.playback.group()->setMode(GroupMode::HostControl);
        QTRY_VERIFY_WITH_TIMEOUT(!member.playback.group()->canControl(), 10'000);
        QVERIFY(!member.timer->timeAvailable());
        QCOMPARE(member.timer->mode(), SleepTimer::Off);
    }

    void volumeScaleFadesAndRestoresActiveDeckWithoutVolumeSink()
    {
        Fixture f(this, m_data.path(), m_cache.path());
        f.timer->setFadeDuration(350ms);
        f.playback.controller()->setVolume(80);
        Song s = makeSong(QStringLiteral("s1"));
        s.durationMs = 20'000;
        f.playback.controller()->playSongs({s}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), 10'000);

        QSignalSpy finished(f.timer.get(), &SleepTimer::finished);
        f.timer->start(650ms);
        QTRY_VERIFY_WITH_TIMEOUT(f.timer->isFading(), 5'000);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->volumeScale() < 1.0, 5'000);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.player()->volume().value_or(80.0) < 80.0, 5'000);

        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 5'000);
        QTRY_COMPARE_WITH_TIMEOUT(f.playback.controller()->volumeScale(), 1.0, 5'000);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f.playback.player()->volume().value_or(0.0) - 80.0) < 0.5, 5'000);
    }
};

QTEST_MAIN(TestSleepTimer)
#include "tst_sleeptimer.moc"
