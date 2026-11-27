// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_groupglue.cpp to the Rust objects. The C++ test has two devices with the real Playback object.
// The Rust objects have ONE core in the process (decision of the main chat: no per-device handles). So the device under test is the Rust
// device, and the other device is the peer of the C++ group code (CppDevice in groupdevice.h). The cross tests of the group show that the
// C++ and the Rust group code interoperate. The server is the fake server. No test talks to a real server.
//
// PORTED (same names): theLengthOfTheSongStaysTheLengthOfTheLibraryOnEveryDevice (Rust member, 4 s instead of 12 s),
// aMemberInTheModeOfTheHostCannotReplaceTheQueueAndKeepsPlayingWhatThePlayerPlays (Rust member).
//
// NOT PORTED (QSKIP with the same names), because the Rust device has the scripted audio player. It makes no stream request, it has no
// audio position, and it does not play real audio, so the checks of these cases have no meaning here:
//  - localPlayOfAStreamWithoutALengthKeepsTheLengthOfTheLibrary: a stream of the server without a length (no group; the player decides).
//  - aMemberThatPlaysAnAlbumPlaysItInStepWithTheHost (and its _data): the difference of the audio positions of two devices.
//  - everyDeviceScrobblesEachSongOnceOnItsOwnAccount: two servers, and the play time of the real audio.
//  - aMemberThatJoinsLateOnATranscodedStreamStartsTheStreamAtTheTarget, aMemberOnATranscodedStreamFollowsASeekOfTheHostAndAResumeAfterAPause,
//    theNextTrackOfATranscodedStreamStartsAtTheStartAndHasNoOffset, withoutALimitTheStreamHasNoOffset: the "timeOffset" of the stream
//    requests that the player sends to the server.
// The group logic that these cases touch (the sync of the position, the drift, the gapless change) has its own tests in the crates
// flutterplay-group and flutterplay-group-sync, and the audio of the Rust player is checked by the tests of flutterplay-mpv.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "ui/autotests/groupdevice.h"

#include <KLocalizedString>

#include <QDir>
#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 30'000;
/// The length of the songs of the fake server in milliseconds. The Subsonic API gives 200 s and the native API gives 200.44 s.
constexpr qint64 libraryLengthMinMs = 200'000;
constexpr qint64 libraryLengthMaxMs = 200'440;
using RustGroupMode = Rust::GroupPlayback::GroupPlaybackGroupMode;

QVariantMap album(int number)
{
    return {{QStringLiteral("albumId"), QStringLiteral("al0-%1").arg(number)}};
}
} // namespace

class TestGroupGlueRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    MemoryCredentialStore m_credentials;

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
    };

    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.playback->getQueue()->followUpdates();
        f.playback->getQueue()->getModes()->followUpdates();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), waitMs);
    }

    /// The Rust device joins the group of the C++ host.
    static void joinHost(Fixture &f, CppDevice &host)
    {
        f.playback->getGroup()->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getGroup()->inGroupValue(), 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 2, 15'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
    }

    void theLengthOfTheSongStaysTheLengthOfTheLibraryOnEveryDevice()
    {
        FakeNavidrome server(1, 2, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Flutterplay::GroupMode::Equal));
        joinHost(f, host);

        host.playback.play(album(0), 0);
        Rust::PlaybackController &controller = *f.playback->getController();
        QTRY_VERIFY_WITH_TIMEOUT(controller.hasSongValue() && controller.durationValue() > 0, waitMs);
        // The length is the length of the library. It does not change while the song plays.
        QElapsedTimer timer;
        timer.start();
        qint64 minimum = controller.durationValue();
        qint64 maximum = minimum;
        int changes = 0;
        qint64 last = minimum;
        while (timer.elapsed() < 4000) {
            const qint64 now = controller.durationValue();
            minimum = std::min(minimum, now);
            maximum = std::max(maximum, now);
            changes += now != last ? 1 : 0;
            last = now;
            QTest::qWait(50);
        }
        QCOMPARE(changes, 0);
        QVERIFY2(minimum >= libraryLengthMinMs && maximum <= libraryLengthMaxMs, qPrintable(QString::number(minimum)));
    }

    void aMemberInTheModeOfTheHostCannotReplaceTheQueueAndKeepsPlayingWhatThePlayerPlays()
    {
        FakeNavidrome server(1, 2, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Flutterplay::GroupMode::HostControl));
        joinHost(f, host);
        host.playback.play(album(0), 0);
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);

        QSignalSpy refused(f.playback->getGroup(), &Rust::GroupPlayback::commandRefused);
        f.playback->play(album(1), 1);
        QTRY_VERIFY_WITH_TIMEOUT(refused.count() >= 1, waitMs);
        // Songs that the member adds are suggestions. The queue and the song stay as they are.
        f.playback->addToQueue(album(1));
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().suggestions.size()), 3, waitMs);
        QCOMPARE(int(host.group()->state().queue.size()), 3);
        QCOMPARE(queue.property("count").toInt(), 3);
        // The queue of the host stays: the first song is still the first song of the album.
        QCOMPARE(queue.item(0).value<Song>().id, QStringLiteral("s0-0-0"));
    }

    void aMemberWithoutControlReconcilesOptimisticCommandsOnCommandDone()
    {
        FakeNavidrome server(1, 1, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Flutterplay::GroupMode::HostControl));
        joinHost(f, host);
        host.playback.play(album(0), 0);
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        Rust::PlaybackController &controller = *f.playback->getController();
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.hasSongValue(), waitMs);

        // Repeat and shuffle are updated optimistically on the UI queue, refused/ignored by Core
        // because the member lacks control in HostControl mode, and reconciled back via CommandDone.
        controller.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatOne);
        QCOMPARE(queue.property("repeat").toInt(), static_cast<int>(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne));
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("repeat").toInt(), static_cast<int>(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOff), waitMs);

        controller.setShuffle(true);
        QVERIFY(queue.property("shuffle").toBool());
        QTRY_VERIFY_WITH_TIMEOUT(!queue.property("shuffle").toBool(), waitMs);

        // TogglePlayPause flips playing optimistically when a song is loaded, then CommandDone reconciles it back.
        const bool wasPlaying = controller.property("playing").toBool();
        controller.togglePlayPause();
        QCOMPARE(controller.property("playing").toBool(), !wasPlaying);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("playing").toBool(), wasPlaying, waitMs);
    }

    void equalModeSynchronizesPlaybackAndLocalSettingsStayLocal()
    {
        FakeNavidrome server(1, 2, 4);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        // Enable local shuffle before joining to verify shufflePlay in a group still shuffles the list.
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        Rust::PlaybackController &controller = *f.playback->getController();
        queue.setProperty("shuffle", true);
        QTRY_VERIFY_WITH_TIMEOUT(queue.property("shuffle").toBool(), waitMs);

        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Host"), Flutterplay::GroupMode::Equal));
        joinHost(f, host);

        Rust::GroupPlayback *group = f.playback->getGroup();
        QVERIFY(group->canControlValue());
        QTRY_VERIFY_WITH_TIMEOUT(controller.property("speedLocked").toBool(), waitMs);

        host.playback.play(album(0), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 4, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.hasSongValue(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.property("playing").toBool(), waitMs);

        // Member in Equal mode controls Next, Previous, Seek, Pause/Resume, Repeat, and Shuffle across both devices.
        controller.next();
        QTRY_COMPARE_WITH_TIMEOUT(host.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-1"), waitMs);

        controller.previous();
        QTRY_COMPARE_WITH_TIMEOUT(host.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-0"), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"), waitMs);

        controller.seek(25'000);
        QCOMPARE(controller.property("positionMs").toLongLong(), 25'000LL);
        QTRY_VERIFY_WITH_TIMEOUT(controller.property("playing").toBool() && controller.property("positionMs").toLongLong() >= 24'000LL, waitMs);

        controller.togglePlayPause();
        QTRY_VERIFY_WITH_TIMEOUT(!host.group()->playing(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!controller.property("playing").toBool(), waitMs);

        controller.togglePlayPause();
        QTRY_VERIFY_WITH_TIMEOUT(host.group()->playing(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.property("playing").toBool(), waitMs);

        controller.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatAll);
        QTRY_COMPARE_WITH_TIMEOUT(static_cast<int>(group->repeatValue()),
                                  static_cast<int>(Rust::GroupPlayback::GroupPlaybackRepeatMode::All), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(host.group()->repeat(), 1, waitMs);

        controller.setShuffle(true);
        QTRY_VERIFY_WITH_TIMEOUT(group->shuffleValue(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(host.group()->shuffle(), waitMs);
        controller.setShuffle(false);
        QTRY_VERIFY_WITH_TIMEOUT(!group->shuffleValue(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!host.group()->shuffle(), waitMs);

        // Local settings (volume, mute, latency offset) remain local and do not change the host; speed stays locked.
        const int hostVolumeBefore = host.group()->volume();
        controller.setVolume(37);
        QCOMPARE(controller.property("volume").toInt(), 37);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("volume").toInt(), 37, waitMs);
        group->setMute(true);
        QVERIFY(group->muteValue());
        group->setLatencyOffsetMs(120);
        QCOMPARE(group->latencyOffsetMsValue(), 120);

        controller.setProperty("speed", 1.75);
        controller.stepSpeed(1);
        QTest::qWait(150);
        QCOMPARE(controller.property("speed").toDouble(), 1.0);
        QCOMPARE(host.group()->volume(), hostVolumeBefore);

        // ShufflePlay with more songs reorders before sending PlaySongs even when local PlayQueue had shuffle=true.
        f.playback->shufflePlay({});
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 8, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(host.group()->queue()->rowCount(), 8, waitMs);
        QStringList ids;
        for (int row = 0; row < 8; ++row) {
            ids.append(host.group()->queue()->songIdAt(row));
        }
        QStringList sorted = ids;
        sorted.sort();
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), 8);
        QVERIFY(ids != sorted);

        // PlaySong in Equal mode replaces the group queue.
        Song single;
        single.id = QStringLiteral("s0-1-2");
        single.title = QStringLiteral("Single");
        f.playback->playSong(QVariant::fromValue(single));
        QTRY_COMPARE_WITH_TIMEOUT(host.group()->queue()->rowCount(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(host.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-1-2"), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 1, waitMs);

        // Clear in Equal mode clears both devices cleanly without leaving a stuck empty/index mismatch.
        queue.clear();
        QTRY_COMPARE_WITH_TIMEOUT(host.group()->queue()->rowCount(), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 0, waitMs);
        QCOMPARE(queue.property("currentIndex").toInt(), -1);
    }

    void modeSwitchUpdatesControlRightsAndGatesHostControlCommands()
    {
        FakeNavidrome server(1, 2, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice host(server, m_credentials);
        QVERIFY(host.waitReady());
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Host"), Flutterplay::GroupMode::Equal));
        joinHost(f, host);

        Rust::GroupPlayback *group = f.playback->getGroup();
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        Rust::PlaybackController &controller = *f.playback->getController();

        host.playback.play(album(0), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"), waitMs);
        QVERIFY(group->canControlValue());

        // Switch Equal -> HostControl: member loses control rights and controls_at_once() becomes false.
        host.group()->setMode(Flutterplay::GroupMode::HostControl);
        QTRY_VERIFY_WITH_TIMEOUT(!group->canControlValue(), waitMs);
        QCOMPARE(group->modeValue(), RustGroupMode::HostControl);

        // Commands gated by controls_at_once() must NOT mutate UI state optimistically when refused.
        const qint64 posBefore = controller.property("positionMs").toLongLong();
        controller.seek(40'000);
        QCOMPARE(controller.property("positionMs").toLongLong(), posBefore);

        controller.next();
        QCOMPARE(queue.property("currentIndex").toInt(), 0);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"));

        queue.clear();
        QCOMPARE(queue.property("count").toInt(), 3);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"));

        Song forbidden;
        forbidden.id = QStringLiteral("s0-1-0");
        forbidden.title = QStringLiteral("Forbidden");
        QSignalSpy refused(group, &Rust::GroupPlayback::commandRefused);
        f.playback->playSong(QVariant::fromValue(forbidden));
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"));
        QCOMPARE(queue.property("currentIndex").toInt(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(refused.count() >= 1, waitMs);

        // Local volume still changes locally in HostControl mode, while speed remains locked.
        controller.setVolume(28);
        QCOMPARE(controller.property("volume").toInt(), 28);
        QTRY_COMPARE_WITH_TIMEOUT(controller.property("volume").toInt(), 28, waitMs);
        controller.setProperty("speed", 1.5);
        QTest::qWait(150);
        QCOMPARE(controller.property("speed").toDouble(), 1.0);
        QCOMPARE(host.group()->queue()->rowCount(), 3);
        QCOMPARE(host.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-0"));

        // Switch HostControl -> Equal: member regains control and can advance playback.
        host.group()->setMode(Flutterplay::GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(group->canControlValue(), waitMs);
        QCOMPARE(group->modeValue(), RustGroupMode::Equal);
        controller.next();
        QCOMPARE(queue.property("currentIndex").toInt(), 1);
        QCOMPARE(controller.property("currentSong").value<Song>().id, QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(host.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"), waitMs);
    }

    void hostSwitchesModeAndControlsInBothModes()
    {
        FakeNavidrome server(1, 2, 3);
        serveAudio(server);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        CppDevice member(server, m_credentials);
        QVERIFY(member.waitReady());

        Rust::GroupPlayback *group = f.playback->getGroup();
        Rust::PlayQueueModel &queue = *f.playback->getQueue();
        Rust::PlaybackController &controller = *f.playback->getController();

        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Host"), RustGroupMode::Equal));
        QVERIFY(group->inGroupValue());
        QVERIFY(group->canControlValue());

        member.group()->join(QStringLiteral("127.0.0.1"), group->port(), group->joinKeyValue(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member.group()->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(group->memberCountValue(), 2, waitMs);

        f.playback->play(album(0), 0);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(member.group()->queue()->rowCount(), 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(member.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-0"), waitMs);

        // Host switches Equal -> HostControl: mode updates optimistically and propagates to peer, while host keeps control.
        group->setMode(RustGroupMode::HostControl);
        QCOMPARE(group->modeValue(), RustGroupMode::HostControl);
        QVERIFY(group->canControlValue());
        QTRY_COMPARE_WITH_TIMEOUT(member.group()->mode(), Flutterplay::GroupMode::HostControl, waitMs);
        QTest::qWait(100);
        QCOMPARE(group->modeValue(), RustGroupMode::HostControl);

        // Host still controls playback, queue edits, and clear in HostControl mode.
        controller.next();
        QCOMPARE(queue.property("currentIndex").toInt(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(member.playback.controller()->queue()->currentSong().id, QStringLiteral("s0-0-1"), waitMs);

        QVERIFY(queue.removeAt(2));
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(member.group()->queue()->rowCount(), 2, waitMs);

        // Host switches back HostControl -> Equal.
        group->setMode(RustGroupMode::Equal);
        QCOMPARE(group->modeValue(), RustGroupMode::Equal);
        QTRY_COMPARE_WITH_TIMEOUT(member.group()->mode(), Flutterplay::GroupMode::Equal, waitMs);
        QVERIFY(group->canControlValue());

        queue.clear();
        QCOMPARE(queue.property("count").toInt(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(member.group()->queue()->rowCount(), 0, waitMs);
    }

    void localPlayOfAStreamWithoutALengthKeepsTheLengthOfTheLibrary()
    {
        QSKIP("not ported: the Rust device has the scripted player, which makes no stream request (see the head of the file)");
    }

    void aMemberThatPlaysAnAlbumPlaysItInStepWithTheHost()
    {
        QSKIP("not ported: needs the audio position of two devices (see the head of the file)");
    }

    void everyDeviceScrobblesEachSongOnceOnItsOwnAccount()
    {
        QSKIP("not ported: needs two servers and the play time of real audio (see the head of the file)");
    }

    void aMemberThatJoinsLateOnATranscodedStreamStartsTheStreamAtTheTarget()
    {
        QSKIP("not ported: needs the timeOffset of the stream requests (see the head of the file)");
    }

    void aMemberOnATranscodedStreamFollowsASeekOfTheHostAndAResumeAfterAPause()
    {
        QSKIP("not ported: needs the timeOffset of the stream requests (see the head of the file)");
    }

    void theNextTrackOfATranscodedStreamStartsAtTheStartAndHasNoOffset()
    {
        QSKIP("not ported: needs the timeOffset of the stream requests (see the head of the file)");
    }

    void withoutALimitTheStreamHasNoOffset()
    {
        QSKIP("not ported: needs the timeOffset of the stream requests (see the head of the file)");
    }
};

QTEST_MAIN(TestGroupGlueRs)
#include "tst_groupglue.moc"
