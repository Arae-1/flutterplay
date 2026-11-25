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
// araeplay-group and araeplay-group-sync, and the audio of the Rust player is checked by the tests of araeplay-mpv.
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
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

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int waitMs = 30'000;
/// The length of the songs of the fake server in milliseconds. The Subsonic API gives 200 s and the native API gives 200.44 s.
constexpr qint64 libraryLengthMinMs = 200'000;
constexpr qint64 libraryLengthMaxMs = 200'440;
using GroupMode = Rust::GroupPlayback::GroupPlaybackGroupMode;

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
        KLocalizedString::setApplicationDomain("araeplay");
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
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Araeplay::GroupMode::Equal));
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
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Araeplay::GroupMode::HostControl));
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
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), Araeplay::GroupMode::HostControl));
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
