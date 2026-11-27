// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the view-level cases of src/core/player/autotests/tst_playbackcontroller.cpp to the Rust view PlaybackController (crate
// flutterplay_desktop, module playback_controller). The logic of the playback (the order of songs, the gapless play, the speed of a song that
// starts) is in the crate flutterplay-playback, where the cases with the same names are (accepted by the main chat).
//
// The view sends its commands to the core. The test reads them with the recorder of testing.rs (playback_commands). The view takes the
// updates of the core: the test sends them with the feed hooks (playback_feed_*), as the core would send them.
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <QCoreApplication>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

using namespace Flutterplay;

namespace
{
/// The commands sent since the last call, as their Debug text joined by " | " (see testing.rs).
QString commands()
{
    const auto text = Flutterplay::Testing::playback_commands();
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

/// Let the Qt thread run the updates that the feed hooks queued.
void flush()
{
    QCoreApplication::processEvents();
}

/// The player state as the core sends it. An empty song id is no song.
void feed(bool playing, const char *songId, qint64 positionMs, qint64 durationMs, int volume, double speed, bool hasNext,
          bool speedLocked = false, bool pitchCorrection = true)
{
    Flutterplay::Testing::playback_feed_state(playing, ::rust::Str(songId), positionMs, durationMs, volume, speed, hasNext, speedLocked,
                                           pitchCorrection);
    flush();
}
} // namespace

class TestPlaybackControllerRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    /// The view starts as the C++ class starts: the volume is full, the speed is normal, and the pitch correction is on.
    void initTestCase()
    {
        Rust::PlaybackController controller;
        QCOMPARE(controller.property("volume").toInt(), 100);
        QCOMPARE(controller.property("speed").toDouble(), 1.0);
        QCOMPARE(controller.property("pitchCorrection").toBool(), true);
        QCOMPARE(controller.property("hasSong").toBool(), false);
    }

    void playIndexStartsThatSong()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.playIndex(2);
        controller.playIndex(-1);
        QCOMPARE(commands(), QStringLiteral("PlayIndex(2)"));
    }

    void pauseAndResume()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.pause();
        controller.play();
        controller.togglePlayPause();
        QCOMPARE(commands(), QStringLiteral("Pause | Resume | TogglePlayPause"));
    }

    void stopResetsThePosition()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.stop();
        QCOMPARE(commands(), QStringLiteral("Stop"));
    }

    void seekMovesThePosition()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.seek(5000);
        QCOMPARE(commands(), QStringLiteral("Seek { position_ms: 5000 }"));
    }

    void nextAndPreviousMoveTheQueue()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.next();
        controller.previous();
        QCOMPARE(commands(), QStringLiteral("Next | Previous"));
    }

    void volumeStaysInRange()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.setProperty("volume", 150);
        // 150 clamps to the current 100: no change, so no command.
        QCOMPARE(commands(), QString());
        QCOMPARE(controller.property("volume").toInt(), 100);
        controller.setProperty("volume", -5);
        // The value shows at once, as the C++ controller shows it. The step starts from it.
        QCOMPARE(controller.property("volume").toInt(), 0);
        controller.stepVolume(1);
        QCOMPARE(commands(), QStringLiteral("SetVolume(0) | SetVolume(5)"));
        QCOMPARE(controller.property("volume").toInt(), 5);
        // The value of the core changes it again.
        feed(false, "", 0, 0, 40, 1.0, false);
        QCOMPARE(controller.property("volume").toInt(), 40);
    }

    void speedStaysInRangeAndGoesToThePlayer()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.setProperty("speed", 9.0);
        controller.setProperty("speed", 0.1);
        // The step starts from the speed shown at once (0.25), as the C++ controller does: 0.25 + 0.05.
        controller.stepSpeed(1);
        QCOMPARE(commands(), QStringLiteral("SetSpeed(4.0) | SetSpeed(0.25) | SetSpeed(0.3)"));
        QCOMPARE(controller.property("minSpeed").toDouble(), 0.25);
        QCOMPARE(controller.property("maxSpeed").toDouble(), 4.0);
        QCOMPARE(controller.property("speedStep").toDouble(), 0.05);
        feed(true, "a", 0, 0, 100, 1.25, false);
        QCOMPARE(controller.property("speed").toDouble(), 1.25);
    }

    void pitchCorrectionIsOnByDefaultAndGoesToThePlayer()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        QCOMPARE(controller.property("pitchCorrection").toBool(), true);
        controller.setProperty("pitchCorrection", false);
        QCOMPARE(commands(), QStringLiteral("SetPitchCorrection(false)"));
        QCOMPARE(controller.property("pitchCorrection").toBool(), true);
        feed(false, "", 0, 0, 100, 1.0, false);
    }

    /// The speed the user chose stays when another song starts. The chosen speed is the value the core sends with the song.
    void theSpeedStaysAfterAnotherSongStarts()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        feed(true, "a", 0, 180000, 100, 1.25, true);
        QCOMPARE(controller.property("speed").toDouble(), 1.25);
        feed(true, "b", 0, 200000, 100, 1.25, false);
        QCOMPARE(controller.property("speed").toDouble(), 1.25);
        QCOMPARE(controller.property("hasSong").toBool(), true);
        QCOMPARE(commands(), QString());
    }

    /// The group owns the speed while it plays: the user cannot change the speed or the pitch correction. When the group lets go, the
    /// speed of the user is back. The core sends the lock and the values; the view sends no command while the speed is locked.
    void theGroupOwnsTheSpeedAndTheUserSpeedReturns()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        feed(true, "a", 0, 180000, 100, 2.0, false, false, false);
        QCOMPARE(controller.property("speedLocked").toBool(), false);

        feed(true, "a", 0, 180000, 100, 2.0, false, true, false);
        QCOMPARE(controller.property("speedLocked").toBool(), true);
        controller.setProperty("speed", 3.0);
        controller.setProperty("pitchCorrection", true);
        QCOMPARE(commands(), QString());
        QCOMPARE(controller.property("speed").toDouble(), 2.0);
        QCOMPARE(controller.property("pitchCorrection").toBool(), false);

        // The lock ends: the speed of the user is back, and the view sends the speed of the user again on a change.
        feed(true, "a", 0, 180000, 100, 2.0, false, false, false);
        QCOMPARE(controller.property("speedLocked").toBool(), false);
        controller.setProperty("speed", 3.0);
        QCOMPARE(commands(), QStringLiteral("SetSpeed(3.0)"));
    }

    void setRepeatSendsTheModeOfTheQueue()
    {
        Rust::PlaybackController controller;
        controller.followUpdates();
        controller.recordCommands();
        controller.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatAll);
        controller.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatOff);
        QCOMPARE(commands(), QStringLiteral("SetRepeat(All) | SetRepeat(Off)"));
    }

    /// The contract of the view is the contract of the C++ class (PlaybackController.json), with the members of the omit and add file
    /// (PlaybackController.rust-omit.json). Each entry of the file has a reason; checkRustDelta gives the first broken rule.
    void theContractOfPlaybackControllerStaysTheSame()
    {
        Rust::PlaybackController controller;
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/PlaybackController.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "PlaybackController.json");
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();

        QFile omitFile(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/PlaybackController.rust-omit.json"));
        QVERIFY2(omitFile.open(QIODevice::ReadOnly), "PlaybackController.rust-omit.json");
        const QJsonObject delta = QJsonDocument::fromJson(omitFile.readAll()).object();

        const QJsonObject actual = Testing::dumpContract(Rust::PlaybackController::staticMetaObject);
        QJsonObject cppPart;
        QJsonObject rustPart;
        const QString problem = Testing::checkRustDelta(golden, actual, delta, &cppPart, &rustPart);
        QVERIFY2(problem.isEmpty(), qPrintable(problem));

        // The registration (the "qml" key) is not a member of the view. It is compared in tst_qmlcontract.
        cppPart.remove(QStringLiteral("qml"));
        rustPart.remove(QStringLiteral("qml"));
        QCOMPARE(QString::fromUtf8(QJsonDocument(rustPart).toJson()).split(QLatin1Char('\n')),
                 QString::fromUtf8(QJsonDocument(cppPart).toJson()).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestPlaybackControllerRs)
#include "tst_playbackcontroller.moc"
