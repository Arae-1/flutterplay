// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/mpvplayer.h"
#include "core/player/replaygain.h"
#include "wavsupport.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>

using namespace Araeplay;
using Mode = ReplayGainSettings::Mode;

namespace
{
constexpr double kNaN = std::numeric_limits<double>::quiet_NaN();

Song songWith(double trackGain, double albumGain, double trackPeak = kNaN, double albumPeak = kNaN)
{
    Song song;
    song.id = QStringLiteral("s");
    song.replayGainTrackGain = trackGain;
    song.replayGainAlbumGain = albumGain;
    song.replayGainTrackPeak = trackPeak;
    song.replayGainAlbumPeak = albumPeak;
    return song;
}

ReplayGainSettings settings(Mode mode)
{
    ReplayGainSettings result;
    result.mode = mode;
    return result;
}
} // namespace

class TestReplayGain : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 20000;
    static constexpr int rate = 44100;

    QTemporaryDir m_dir;
    int m_renders = 0;

    /// A player with the output "pcm", which writes the audio faster than real time into a file. Its path is "output".
    struct Rig {
        MpvPlayer player;
        QString output;
    };
    void startRig(Rig &rig)
    {
        rig.output = m_dir.filePath(QStringLiteral("out-%1.wav").arg(m_renders++));
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("pcm");
        options.extraOptions.insert(QStringLiteral("ao-pcm-file"), rig.output);
        options.extraOptions.insert(QStringLiteral("audio-format"), QStringLiteral("s16"));
        options.extraOptions.insert(QStringLiteral("audio-channels"), QStringLiteral("mono"));
        QString error;
        if (!rig.player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
    }

    double level(const Rig &rig, double from, double to) const
    {
        return Wav::rms(rig.output, from, to, rate);
    }

    QString sine(const QString &name, double seconds)
    {
        return Wav::writeSine(m_dir.filePath(name), 1000.0, seconds, 0.25, rate);
    }

    static double db(double ratio)
    {
        return 20.0 * std::log10(ratio);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
    }

    void offGivesNoGain()
    {
        ReplayGainSettings off = settings(Mode::Off);
        off.preampDb = 5.0;
        off.fallbackDb = -3.0;
        QCOMPARE(off.gainDb(songWith(-6.0, -7.0, 0.9, 0.9), true), 0.0);
        QCOMPARE(off.gainDb(songWith(kNaN, kNaN), false), 0.0);
    }

    void trackModeUsesTheTrackGain()
    {
        const Song song = songWith(-6.5, -9.0);
        QCOMPARE(settings(Mode::Track).gainDb(song, true), -6.5);
        QCOMPARE(settings(Mode::Track).gainDb(song, false), -6.5);
    }

    void albumModeUsesTheAlbumGainOrTheTrackGain()
    {
        QCOMPARE(settings(Mode::Album).gainDb(songWith(-6.5, -9.0), false), -9.0);
        // A song without an album gain gets its track gain.
        QCOMPARE(settings(Mode::Album).gainDb(songWith(-6.5, kNaN), false), -6.5);
    }

    void trackModeDoesNotUseTheAlbumGain()
    {
        ReplayGainSettings track = settings(Mode::Track);
        track.fallbackDb = -4.0;
        QCOMPARE(track.gainDb(songWith(kNaN, -9.0), false), -4.0);
    }

    void autoModeFollowsTheOrderOfTheQueue()
    {
        const Song song = songWith(-6.5, -9.0);
        QCOMPARE(settings(Mode::Auto).gainDb(song, true), -9.0);
        QCOMPARE(settings(Mode::Auto).gainDb(song, false), -6.5);
    }

    void preampIsAddedToTheGain()
    {
        ReplayGainSettings track = settings(Mode::Track);
        track.preampDb = 2.5;
        QCOMPARE(track.gainDb(songWith(-6.0, kNaN), false), -3.5);
    }

    void aSongWithoutDataGetsTheFallbackWithoutThePreamp()
    {
        ReplayGainSettings track = settings(Mode::Track);
        track.preampDb = 5.0;
        track.fallbackDb = -7.0;
        QCOMPARE(track.gainDb(songWith(kNaN, kNaN), false), -7.0);
        track.fallbackDb = 0.0;
        QCOMPARE(track.gainDb(songWith(kNaN, kNaN), false), 0.0);
    }

    void clippingPreventionLimitsThePeak()
    {
        ReplayGainSettings track = settings(Mode::Track);
        // A peak of 0.8 can go up by 1.938 dB before it reaches full scale.
        const double limit = -20.0 * std::log10(0.8);
        QCOMPARE(track.gainDb(songWith(3.0, kNaN, 0.8), false), limit);
        // A lower gain is not changed.
        QCOMPARE(track.gainDb(songWith(1.0, kNaN, 0.8), false), 1.0);
        // A peak above full scale lowers a gain of 0 dB.
        QVERIFY(track.gainDb(songWith(0.0, kNaN, 2.0), false) < -6.0);
        // No peak value: the gain cannot be positive.
        QCOMPARE(track.gainDb(songWith(3.0, kNaN), false), 0.0);
        QCOMPARE(track.gainDb(songWith(-3.0, kNaN), false), -3.0);
        // The limit comes after the preamp.
        track.preampDb = 4.0;
        QCOMPARE(track.gainDb(songWith(0.0, kNaN, 0.8), false), limit);
    }

    void albumGainUsesTheAlbumPeak()
    {
        const ReplayGainSettings album = settings(Mode::Album);
        QCOMPARE(album.gainDb(songWith(8.0, 8.0, 1.0, 0.5), false), -20.0 * std::log10(0.5));
        // An album gain that is missing gives the track gain with the track peak.
        QCOMPARE(album.gainDb(songWith(8.0, kNaN, 0.5, 1.0), false), -20.0 * std::log10(0.5));
    }

    void clippingPreventionCanBeOff()
    {
        ReplayGainSettings track = settings(Mode::Track);
        track.preventClipping = false;
        QCOMPARE(track.gainDb(songWith(3.0, kNaN, 0.8), false), 3.0);
        QCOMPARE(track.gainDb(songWith(3.0, kNaN), false), 3.0);
    }

    void gainStaysInTheRangeOfMpv()
    {
        ReplayGainSettings track = settings(Mode::Track);
        track.preventClipping = false;
        QCOMPARE(track.gainDb(songWith(40.0, kNaN), false), ReplayGainSettings::kMaxGainDb);
        QCOMPARE(track.gainDb(songWith(-200.0, kNaN), false), ReplayGainSettings::kMinGainDb);
    }

    void valuesAreMovedToTheirRanges()
    {
        ReplayGainSettings wild = settings(Mode::Album);
        wild.preampDb = 99.0;
        wild.fallbackDb = -99.0;
        QCOMPARE(wild.clamped().preampDb, ReplayGainSettings::kMaxPreampDb);
        QCOMPARE(wild.clamped().fallbackDb, ReplayGainSettings::kMinFallbackDb);
        wild.preampDb = kNaN;
        QCOMPARE(wild.clamped().preampDb, 0.0);
        QCOMPARE(wild.clamped().mode, Mode::Album);
    }

    void mpvAppliesTheGainOfAFile()
    {
        const QString input = sine(QStringLiteral("gain.wav"), 3.0);
        Rig flat;
        startRig(flat);
        QSignalSpy flatEnded(&flat.player, &MpvPlayer::fileEnded);
        flat.player.load(input);
        QVERIFY(flatEnded.wait(waitMs));
        const double reference = level(flat, 0.5, 1.5);
        QVERIFY(reference > 1000.0);

        for (const double gain : {-6.0, -12.0, 6.0}) {
            Rig rig;
            startRig(rig);
            QSignalSpy ended(&rig.player, &MpvPlayer::fileEnded);
            rig.player.load(input, false, gain);
            QVERIFY(ended.wait(waitMs));
            const double measured = db(level(rig, 0.5, 1.5) / reference);
            QVERIFY2(std::abs(measured - gain) < 0.15, qPrintable(QStringLiteral("%1 dB gave %2 dB").arg(gain).arg(measured)));
        }
    }

    void aLiveChangeOfTheGainReachesTheFileThatPlays()
    {
        const QString input = sine(QStringLiteral("live.wav"), 30.0);
        Rig rig;
        startRig(rig);
        QSignalSpy loaded(&rig.player, &MpvPlayer::fileLoaded);
        QSignalSpy ended(&rig.player, &MpvPlayer::fileEnded);
        rig.player.load(input);
        QVERIFY(loaded.wait(waitMs));
        rig.player.setGain(-6.0);
        QCOMPARE(rig.player.gain(), -6.0);
        QVERIFY(ended.wait(waitMs));
        // The end of the file has the new gain. The file does not restart: it is one file of 30 s and it ends once.
        const double expected = 0.25 / std::sqrt(2.0) * 32767.0;
        const double late = level(rig, 25.0, 26.0);
        QVERIFY2(std::abs(late / expected - 0.5) < 0.03, qPrintable(QString::number(late / expected)));
        QCOMPARE(ended.count(), 1);
    }

    void aGainBeforeTheFileHasLoadedIsWrittenWhenItHasLoaded()
    {
        const QString input = sine(QStringLiteral("early.wav"), 3.0);
        Rig rig;
        startRig(rig);
        QSignalSpy ended(&rig.player, &MpvPlayer::fileEnded);
        rig.player.load(input);
        rig.player.setGain(-6.0); // The file has not loaded yet.
        QVERIFY(ended.wait(waitMs));
        // 0.25 of full scale as a sine has the RMS 0.25 / sqrt(2) * 32767. -6 dB halves it.
        const double expected = 0.25 / std::sqrt(2.0) * 32767.0 * 0.5;
        QVERIFY2(std::abs(level(rig, 1.0, 2.0) / expected - 1.0) < 0.05, qPrintable(QString::number(level(rig, 1.0, 2.0) / expected)));
    }

    void theNextFileStartsWithItsOwnGain()
    {
        const QString first = sine(QStringLiteral("first.wav"), 3.0);
        const QString second = sine(QStringLiteral("second.wav"), 3.0);
        Rig rig;
        startRig(rig);
        QSignalSpy loaded(&rig.player, &MpvPlayer::fileLoaded);
        QSignalSpy ended(&rig.player, &MpvPlayer::fileEnded);
        rig.player.load(first, false, 0.0);
        QVERIFY(loaded.wait(waitMs));
        rig.player.setNext(second, QStringLiteral("two"), -6.0);
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 2, waitMs);
        QVERIFY(ended.at(0).at(1).toBool()); // The first file went on with the second file.
        QCOMPARE(rig.player.gain(), -6.0);

        const double expected = 0.25 / std::sqrt(2.0) * 32767.0;
        QVERIFY(std::abs(level(rig, 0.5, 1.5) / expected - 1.0) < 0.05);
        QVERIFY(std::abs(level(rig, 3.5, 4.5) / expected - 0.5) < 0.03);
        // The gain changes at the switch of the files: the last part of the first file and the first part of the second file.
        QVERIFY(std::abs(level(rig, 2.7, 2.95) / expected - 1.0) < 0.05);
        QVERIFY(std::abs(level(rig, 3.05, 3.3) / expected - 0.5) < 0.03);
    }

    void aNewCallOfSetNextReplacesTheGainOfTheNextFile()
    {
        const QString first = sine(QStringLiteral("first2.wav"), 2.0);
        const QString second = sine(QStringLiteral("second2.wav"), 2.0);
        Rig rig;
        startRig(rig);
        QSignalSpy loaded(&rig.player, &MpvPlayer::fileLoaded);
        QSignalSpy ended(&rig.player, &MpvPlayer::fileEnded);
        rig.player.load(first);
        QVERIFY(loaded.wait(waitMs));
        rig.player.setNext(second, QStringLiteral("two"), -6.0);
        rig.player.setNext(second, QStringLiteral("two"), -12.0);
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 2, waitMs);
        QCOMPARE(rig.player.gain(), -12.0);
        const double expected = 0.25 / std::sqrt(2.0) * 32767.0;
        QVERIFY2(std::abs(level(rig, 2.5, 3.5) / expected - 0.25) < 0.02, qPrintable(QString::number(level(rig, 2.5, 3.5) / expected)));
    }
};

QTEST_GUILESS_MAIN(TestReplayGain)
#include "tst_replaygain.moc"
