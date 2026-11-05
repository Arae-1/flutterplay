// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/equalizer.h"
#include "core/player/mpvplayer.h"

#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>
#include <numbers>

using namespace Araeplay;

class TestEqualizer : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 20000;
    static constexpr int rate = 44100;

    QTemporaryDir m_dir;

    /// A mono WAV file with a sine of the frequency "hz" and the peak amplitude 0.25.
    QString writeSine(const QString &name, double hz, double seconds, int sampleRate = rate)
    {
        const QString path = m_dir.filePath(name);
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly)) {
            qFatal("cannot write %s", qPrintable(path));
        }
        const quint32 samples = static_cast<quint32>(seconds * sampleRate);
        QByteArray header;
        const auto put32 = [&header](quint32 value) {
            for (int i = 0; i < 4; ++i) {
                header.append(static_cast<char>((value >> (8 * i)) & 0xff));
            }
        };
        const auto put16 = [&header](quint16 value) {
            header.append(static_cast<char>(value & 0xff));
            header.append(static_cast<char>(value >> 8));
        };
        header.append("RIFF");
        put32(36 + samples * 2);
        header.append("WAVEfmt ");
        put32(16);
        put16(1); // PCM
        put16(1); // mono
        put32(sampleRate);
        put32(sampleRate * 2);
        put16(2);
        put16(16);
        header.append("data");
        put32(samples * 2);
        file.write(header);
        QByteArray data(static_cast<qsizetype>(samples) * 2, '\0');
        for (quint32 i = 0; i < samples; ++i) {
            const auto value = static_cast<qint16>(std::lround(0.25 * 32767.0 * std::sin(2.0 * std::numbers::pi * hz * i / sampleRate)));
            data[i * 2] = static_cast<char>(value & 0xff);
            data[i * 2 + 1] = static_cast<char>((value >> 8) & 0xff);
        }
        file.write(data);
        return path;
    }

    /// The RMS of the mono 16 bit WAV file that the mpv output "pcm" wrote, between two times. The file has the rate "rate".
    static double rms(const QString &path, double fromSeconds, double toSeconds)
    {
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly)) {
            return -1.0;
        }
        const QByteArray bytes = file.readAll();
        const qsizetype headerSize = 44;
        double sum = 0.0;
        qsizetype count = 0;
        for (qsizetype frame = static_cast<qsizetype>(fromSeconds * rate); frame < static_cast<qsizetype>(toSeconds * rate); ++frame) {
            const qsizetype at = headerSize + frame * 2;
            if (at + 2 > bytes.size()) {
                break;
            }
            const auto sample = static_cast<qint16>(static_cast<quint8>(bytes[at]) | (static_cast<quint8>(bytes[at + 1]) << 8));
            sum += static_cast<double>(sample) * sample;
            ++count;
        }
        return count > 0 ? std::sqrt(sum / count) : -1.0;
    }

    /// Play a file through the equalizer with the output "pcm", which is faster than real time, and measure the level.
    double renderedLevel(const EqualizerSettings &settings, const QString &input)
    {
        const QString output = m_dir.filePath(QStringLiteral("out-%1.wav").arg(m_renders++));
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("pcm");
        options.extraOptions.insert(QStringLiteral("ao-pcm-file"), output);
        // The output has the format of the file: mono, with 16 bit samples.
        options.extraOptions.insert(QStringLiteral("audio-format"), QStringLiteral("s16"));
        options.extraOptions.insert(QStringLiteral("audio-channels"), QStringLiteral("mono"));
        QString error;
        if (!player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        player.setEqualizer(settings);
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        QSignalSpy ended(&player, &MpvPlayer::fileEnded);
        player.load(input);
        if (!ended.wait(waitMs)) {
            return -1.0;
        }
        return rms(output, 0.5, 1.5);
    }

    static EqualizerSettings withBand(int band, double gainDb)
    {
        EqualizerSettings settings;
        settings.enabled = true;
        settings.autoHeadroom = false;
        settings.gainsDb[band] = gainDb;
        return settings;
    }

    int m_renders = 0;

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
    }

    void thereAreTenBandsFrom31HzTo16kHz()
    {
        QCOMPARE(EqualizerSettings::kBands, 10);
        QCOMPARE(EqualizerSettings::kFrequenciesHz.front(), 31.25);
        QCOMPARE(EqualizerSettings::kFrequenciesHz.back(), 16000.0);
        for (int band = 1; band < EqualizerSettings::kBands; ++band) {
            QCOMPARE(EqualizerSettings::kFrequenciesHz[band], EqualizerSettings::kFrequenciesHz[band - 1] * 2.0);
        }
    }

    void filterStringForFlatGains()
    {
        EqualizerSettings settings;
        settings.enabled = true;
        QCOMPARE(settings.filterSpec(),
                 QStringLiteral("@eq:lavfi=[aformat=sample_rates=44100|48000|88200|96000|176400|192000,volume@pre=volume=0.00dB,"
                                "equalizer@b0=f=31.25:t=o:w=1:g=0.00,equalizer@b1=f=62.5:t=o:w=1:g=0.00,"
                                "equalizer@b2=f=125:t=o:w=1:g=0.00,equalizer@b3=f=250:t=o:w=1:g=0.00,"
                                "equalizer@b4=f=500:t=o:w=1:g=0.00,equalizer@b5=f=1000:t=o:w=1:g=0.00,"
                                "equalizer@b6=f=2000:t=o:w=1:g=0.00,equalizer@b7=f=4000:t=o:w=1:g=0.00,"
                                "equalizer@b8=f=8000:t=o:w=1:g=0.00,equalizer@b9=f=16000:t=o:w=1:g=0.00]"));
    }

    void filterStringForGivenGains()
    {
        EqualizerSettings settings = withBand(0, 3.5);
        settings.gainsDb[9] = -12.0;
        settings.preampDb = -2.0;
        const QString spec = settings.filterSpec();
        QVERIFY(spec.startsWith(QStringLiteral("@eq:lavfi=[aformat=sample_rates=44100|48000|88200|96000|176400|192000,volume@pre=volume=-2.00dB,")));
        QVERIFY(spec.contains(QStringLiteral("equalizer@b0=f=31.25:t=o:w=1:g=3.50,")));
        QVERIFY(spec.contains(QStringLiteral("equalizer@b9=f=16000:t=o:w=1:g=-12.00]")));
    }

    void anEqualizerThatIsOffHasNoFilterChain()
    {
        EqualizerSettings settings = withBand(3, 6.0);
        settings.enabled = false;
        QVERIFY(settings.filterSpec().isEmpty());
        // A live filter that stays in the chain gets zero values, so it does nothing.
        const auto values = settings.filterValues();
        for (double value : values) {
            QCOMPARE(value, 0.0);
        }
    }

    void valuesOutOfRangeAreMovedToTheRange()
    {
        EqualizerSettings settings;
        settings.preampDb = 40.0;
        settings.gainsDb[2] = -30.0;
        settings.gainsDb[3] = 30.0;
        const EqualizerSettings clamped = settings.clamped();
        QCOMPARE(clamped.preampDb, EqualizerSettings::kMaxPreampDb);
        QCOMPARE(clamped.gainsDb[2], EqualizerSettings::kMinGainDb);
        QCOMPARE(clamped.gainsDb[3], EqualizerSettings::kMaxGainDb);
    }

    void headroomIsTheHighestBoostOfTheCurve()
    {
        EqualizerSettings flat;
        QCOMPARE(flat.headroomDb(), 0.0);
        // One band: the boost at its centre is its gain.
        QVERIFY(std::abs(withBand(5, 6.0).headroomDb() - 6.0) < 0.15);
        // Only cuts need no headroom.
        QCOMPARE(withBand(5, -9.0).headroomDb(), 0.0);
        // Bands next to each other add up. The peak is higher than the highest gain.
        EqualizerSettings wide = withBand(4, 6.0);
        wide.gainsDb[5] = 6.0;
        wide.gainsDb[6] = 6.0;
        QVERIFY(wide.headroomDb() > 8.0);
        EqualizerSettings all;
        all.gainsDb.fill(12.0);
        QVERIFY(all.headroomDb() > 12.0);
    }

    void outputGainHasThePreampAndTheHeadroom()
    {
        EqualizerSettings settings = withBand(5, 6.0);
        settings.preampDb = 1.0;
        QCOMPARE(settings.outputGainDb(), 1.0);
        settings.autoHeadroom = true;
        QVERIFY(std::abs(settings.outputGainDb() - (1.0 - settings.headroomDb())) < 1e-9);
        QVERIFY(settings.outputGainDb() < -4.0);
    }

    void builtInPresetsAreValid()
    {
        const QList<EqualizerPreset> &presets = builtInEqualizerPresets();
        QCOMPARE(presets.first().id, QStringLiteral("flat"));
        QVERIFY((presets.first().gainsDb == std::array<double, EqualizerSettings::kBands>{}));
        QSet<QString> ids;
        for (const EqualizerPreset &preset : presets) {
            QVERIFY(preset.isBuiltIn());
            QVERIFY(!ids.contains(preset.id));
            ids.insert(preset.id);
            for (double gain : preset.gainsDb) {
                QVERIFY(gain >= EqualizerSettings::kMinGainDb && gain <= EqualizerSettings::kMaxGainDb);
            }
        }
        QVERIFY(presets.size() >= 5);
    }

    void mpvAppliesTheGainOfABand()
    {
        const QString input = writeSine(QStringLiteral("sine1k.wav"), 1000.0, 3.0);
        const double flat = renderedLevel(EqualizerSettings{}, input);
        QVERIFY(flat > 1000.0);
        // +6 dB at the centre frequency of the band doubles the amplitude.
        const double boosted = renderedLevel(withBand(5, 6.0), input);
        QVERIFY2(std::abs(boosted / flat - 2.0) < 0.06, qPrintable(QString::number(boosted / flat)));
        // A band far from the tone does not change it.
        const double other = renderedLevel(withBand(0, 12.0), input);
        QVERIFY2(std::abs(other / flat - 1.0) < 0.03, qPrintable(QString::number(other / flat)));
        // A cut of 6 dB halves the amplitude.
        const double cut = renderedLevel(withBand(5, -6.0), input);
        QVERIFY2(std::abs(cut / flat - 0.5) < 0.03, qPrintable(QString::number(cut / flat)));
    }

    void filesWithALowSampleRateAreResampledAndWork()
    {
        // The bands at 8 kHz and 16 kHz are above half of the rate of these files. They must not break the chain.
        const QString low = writeSine(QStringLiteral("sine1k-8k.wav"), 1000.0, 3.0, 8000);
        const QString mid = writeSine(QStringLiteral("sine1k-32k.wav"), 1000.0, 3.0, 32000);
        for (const QString &input : {low, mid}) {
            const double flat = renderedLevel(EqualizerSettings{}, input);
            QVERIFY(flat > 1000.0);
            const double boosted = renderedLevel(withBand(5, 6.0), input);
            QVERIFY2(std::abs(boosted / flat - 2.0) < 0.08, qPrintable(input + QStringLiteral(" ") + QString::number(boosted / flat)));
            // Bands that are above half of the rate keep a normal gain, and the sound has no break.
            EqualizerSettings highBands = withBand(9, 12.0);
            highBands.gainsDb[8] = 12.0;
            QVERIFY(std::abs(renderedLevel(highBands, input) / flat - 1.0) < 0.05);
        }
    }

    void liveChangesOfAllBandsWorkWithALowSampleRate()
    {
        const QString input = writeSine(QStringLiteral("sine-low-long.wav"), 440.0, 30.0, 8000);
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        EqualizerSettings settings;
        settings.enabled = true;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1, waitMs);
        player.load(input);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(player.timePos().value_or(0) > 0.3, waitMs);
        for (int band = 0; band < EqualizerSettings::kBands; ++band) {
            settings.gainsDb[band] = 3.0;
            player.setEqualizer(settings);
            QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 2 + band, waitMs);
            QCOMPARE(applied.last().first().toBool(), true);
        }
        QTest::qWait(500);
        QCOMPARE(player.state(), PlaybackState::Playing);
    }

    void anEqualizerThatIsOffDoesNotChangeTheSound()
    {
        const QString input = writeSine(QStringLiteral("sine1k-off.wav"), 1000.0, 3.0);
        const double flat = renderedLevel(EqualizerSettings{}, input);
        EqualizerSettings off = withBand(5, 12.0);
        off.enabled = false;
        QVERIFY(std::abs(renderedLevel(off, input) / flat - 1.0) < 0.01);
    }

    void preampAndHeadroomMoveTheLevel()
    {
        const QString input = writeSine(QStringLiteral("sine1k-preamp.wav"), 1000.0, 3.0);
        const double flat = renderedLevel(EqualizerSettings{}, input);
        EqualizerSettings preamp = withBand(5, 0.0);
        preamp.preampDb = -6.0;
        QVERIFY(std::abs(renderedLevel(preamp, input) / flat - 0.5) < 0.03);
        // With the automatic headroom, a boost of one band does not make the tone louder than the flat curve.
        EqualizerSettings headroom = withBand(5, 6.0);
        headroom.autoHeadroom = true;
        const double level = renderedLevel(headroom, input);
        QVERIFY2(std::abs(level / flat - 1.0) < 0.08, qPrintable(QString::number(level / flat)));
    }

    void changesWhileAFilePlaysGoToTheLiveFilters()
    {
        const QString input = writeSine(QStringLiteral("sine-long.wav"), 440.0, 30.0);
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        QList<PlaybackState> states;
        connect(&player, &MpvPlayer::stateChanged, this, [&states](PlaybackState state) {
            states.append(state);
        });
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        QSignalSpy loaded(&player, &MpvPlayer::fileLoaded);
        QSignalSpy errors(&player, &MpvPlayer::errorOccurred);

        // No equalizer in the chain: the switch on builds it once, with no file loaded.
        EqualizerSettings settings;
        settings.enabled = true;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1, waitMs);
        QCOMPARE(applied.last().first().toBool(), false);

        player.load(input);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(player.timePos().value_or(0) > 0.3, waitMs);
        QCOMPARE(applied.count(), 1);
        states.clear();

        // Gains change while the file plays. The filters take them live: no new chain, no restart of the file.
        for (int step = 1; step <= 5; ++step) {
            settings.gainsDb[step] = step;
            player.setEqualizer(settings);
            QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1 + step, waitMs);
            QCOMPARE(applied.last().first().toBool(), true);
        }
        settings.preampDb = -3.0;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 7, waitMs);
        QCOMPARE(applied.last().first().toBool(), true);
        // A switch off, and on again, also goes to the live filters.
        settings.enabled = false;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 8, waitMs);
        QCOMPARE(applied.last().first().toBool(), true);
        settings.enabled = true;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 9, waitMs);
        QCOMPARE(applied.last().first().toBool(), true);
        // The same values again need no command.
        player.setEqualizer(settings);
        QTest::qWait(200);
        QCOMPARE(applied.count(), 9);

        QCOMPARE(loaded.count(), 1);
        QVERIFY(states.isEmpty());
        QCOMPARE(player.state(), PlaybackState::Playing);
        QVERIFY(errors.isEmpty());
        QVERIFY(player.timePos().value_or(0) > 0.3);
    }

    void aSwitchOnWhileAFilePlaysBuildsTheChainOnce()
    {
        const QString input = writeSine(QStringLiteral("sine-long2.wav"), 440.0, 30.0);
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        QSignalSpy loaded(&player, &MpvPlayer::fileLoaded);
        player.load(input);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        EqualizerSettings settings = withBand(2, 4.0);
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1, waitMs);
        QCOMPARE(applied.last().first().toBool(), false);
        // The chain is there now. The next change is live.
        settings.gainsDb[2] = 5.0;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 2, waitMs);
        QCOMPARE(applied.last().first().toBool(), true);
        QCOMPARE(loaded.count(), 1);
    }

    void aNewFileGetsTheLatestValues()
    {
        const QString first = writeSine(QStringLiteral("sine-first.wav"), 440.0, 2.0);
        const QString second = writeSine(QStringLiteral("sine-second.wav"), 440.0, 3.0);
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        QSignalSpy loaded(&player, &MpvPlayer::fileLoaded);
        EqualizerSettings settings = withBand(2, 4.0);
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1, waitMs);

        player.load(first);
        player.setNext(second);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        settings.gainsDb[2] = 7.0;
        player.setEqualizer(settings);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 2, waitMs);
        QCOMPARE(applied.last().first().toBool(), true);
        // The chain of the second file comes from the older value of "af". The player writes the new values when the file starts.
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 3, waitMs);
        QCOMPARE(applied.last().first().toBool(), false);
        // Now the value of "af" is up to date. No more writes follow.
        QTest::qWait(300);
        QCOMPARE(applied.count(), 3);
    }
};

QTEST_GUILESS_MAIN(TestEqualizer)
#include "tst_equalizer.moc"
