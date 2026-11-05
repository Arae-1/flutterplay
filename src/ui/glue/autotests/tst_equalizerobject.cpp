// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/equalizer.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTest>

#include <clocale>

using namespace Araeplay;

class TestEqualizerObject : public QObject
{
    Q_OBJECT

private:
    struct Parts {
        Parts()
        {
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!player.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
        }
        MpvPlayer player;
        Equalizer equalizer{&player};
    };

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void startsFlatAndOff()
    {
        Parts parts;
        QVERIFY(!parts.equalizer.enabled());
        QCOMPARE(parts.equalizer.preampDb(), 0.0);
        QVERIFY(parts.equalizer.autoHeadroom());
        QCOMPARE(parts.equalizer.gainsDb().size(), EqualizerSettings::kBands);
        QCOMPARE(parts.equalizer.currentPreset(), QStringLiteral("flat"));
        QCOMPARE(parts.equalizer.bandLabels().size(), EqualizerSettings::kBands);
        QVERIFY(parts.equalizer.presets().size() >= 5);
    }

    void changesReachThePlayer()
    {
        Parts parts;
        QSignalSpy changed(&parts.equalizer, &Equalizer::settingsChanged);
        parts.equalizer.setEnabled(true);
        parts.equalizer.setGain(3, 4.5);
        parts.equalizer.setPreampDb(-2.0);
        parts.equalizer.setAutoHeadroom(false);
        QCOMPARE(changed.count(), 4);
        QCOMPARE(parts.player.equalizer(), parts.equalizer.settings());
        QVERIFY(parts.player.equalizer().enabled);
        QCOMPARE(parts.player.equalizer().gainsDb[3], 4.5);
        QCOMPARE(parts.player.equalizer().preampDb, -2.0);
        // The same value is no change.
        parts.equalizer.setGain(3, 4.5);
        QCOMPARE(changed.count(), 4);
    }

    void valuesStayInTheirRanges()
    {
        Parts parts;
        parts.equalizer.setGain(0, 50.0);
        parts.equalizer.setGain(1, -50.0);
        parts.equalizer.setPreampDb(99.0);
        QCOMPARE(parts.equalizer.gainsDb().at(0).toDouble(), parts.equalizer.maxGainDb());
        QCOMPARE(parts.equalizer.gainsDb().at(1).toDouble(), parts.equalizer.minGainDb());
        QCOMPARE(parts.equalizer.preampDb(), EqualizerSettings::kMaxPreampDb);
        // A band that does not exist does nothing.
        QSignalSpy changed(&parts.equalizer, &Equalizer::settingsChanged);
        parts.equalizer.setGain(-1, 3.0);
        parts.equalizer.setGain(EqualizerSettings::kBands, 3.0);
        QCOMPARE(changed.count(), 0);
    }

    void headroomFollowsTheGains()
    {
        Parts parts;
        QCOMPARE(parts.equalizer.headroomDb(), 0.0);
        parts.equalizer.setGain(5, 6.0);
        QVERIFY(parts.equalizer.headroomDb() > 5.5);
    }

    void aPresetSetsTheGainsAndKeepsTheSwitch()
    {
        Parts parts;
        parts.equalizer.setEnabled(true);
        parts.equalizer.applyPreset(QStringLiteral("bass-boost"));
        QCOMPARE(parts.equalizer.currentPreset(), QStringLiteral("bass-boost"));
        QVERIFY(parts.equalizer.enabled());
        QCOMPARE(parts.equalizer.gainsDb().at(0).toDouble(), 6.0);
        // A change of one gain leaves the preset. The current preset is empty then.
        parts.equalizer.setGain(9, 3.0);
        QVERIFY(parts.equalizer.currentPreset().isEmpty());
        parts.equalizer.applyPreset(QStringLiteral("flat"));
        QCOMPARE(parts.equalizer.currentPreset(), QStringLiteral("flat"));
        // A preset that does not exist does nothing.
        QSignalSpy changed(&parts.equalizer, &Equalizer::settingsChanged);
        parts.equalizer.applyPreset(QStringLiteral("nothing"));
        QCOMPARE(changed.count(), 0);
    }

    void userPresetsCanBeSavedAndDeleted()
    {
        Parts parts;
        parts.equalizer.setGain(2, 5.0);
        parts.equalizer.setPreampDb(-1.5);
        QSignalSpy presetsChanged(&parts.equalizer, &Equalizer::presetsChanged);
        QVERIFY(parts.equalizer.savePreset(QStringLiteral("  My curve ")));
        QCOMPARE(presetsChanged.count(), 1);
        QCOMPARE(parts.equalizer.currentPreset(), QStringLiteral("user:My curve"));
        QCOMPARE(parts.equalizer.userPresets().size(), 1);
        QCOMPARE(parts.equalizer.userPresets().first().name, QStringLiteral("My curve"));
        QVERIFY(!parts.equalizer.userPresets().first().isBuiltIn());
        QVERIFY(parts.equalizer.presets().last().toMap().value(QStringLiteral("name")).toString() == QStringLiteral("My curve"));
        QVERIFY(!parts.equalizer.presets().last().toMap().value(QStringLiteral("builtIn")).toBool());

        // The preset comes back after a change.
        parts.equalizer.applyPreset(QStringLiteral("flat"));
        QVERIFY(parts.equalizer.currentPreset() == QStringLiteral("flat"));
        parts.equalizer.applyPreset(QStringLiteral("user:My curve"));
        QCOMPARE(parts.equalizer.gainsDb().at(2).toDouble(), 5.0);
        QCOMPARE(parts.equalizer.preampDb(), -1.5);

        // The same name replaces the preset.
        parts.equalizer.setGain(2, 6.0);
        QVERIFY(parts.equalizer.savePreset(QStringLiteral("My curve")));
        QCOMPARE(parts.equalizer.userPresets().size(), 1);
        QCOMPARE(parts.equalizer.userPresets().first().gainsDb[2], 6.0);

        parts.equalizer.deletePreset(QStringLiteral("user:My curve"));
        QVERIFY(parts.equalizer.userPresets().isEmpty());
        QVERIFY(parts.equalizer.currentPreset().isEmpty());
        // The gains stay. A built-in preset cannot be deleted.
        QCOMPARE(parts.equalizer.gainsDb().at(2).toDouble(), 6.0);
        const int count = parts.equalizer.presets().size();
        parts.equalizer.deletePreset(QStringLiteral("flat"));
        QCOMPARE(parts.equalizer.presets().size(), count);
    }

    void aPresetNeedsAName()
    {
        Parts parts;
        QVERIFY(!parts.equalizer.canSavePreset(QString()));
        QVERIFY(!parts.equalizer.canSavePreset(QStringLiteral("   ")));
        QVERIFY(!parts.equalizer.savePreset(QStringLiteral("")));
        // The name of a built-in preset is not free, with any case.
        QVERIFY(!parts.equalizer.canSavePreset(QStringLiteral("Flat")));
        QVERIFY(!parts.equalizer.canSavePreset(QStringLiteral("rock")));
        QVERIFY(!parts.equalizer.savePreset(QStringLiteral("Bass boost")));
        QVERIFY(parts.equalizer.userPresets().isEmpty());
        QVERIFY(parts.equalizer.canSavePreset(QStringLiteral("Flat plus")));
    }

    void thePlayerGetsTheSettingsBeforeItStarts()
    {
        MpvPlayer player;
        Equalizer equalizer(&player);
        EqualizerSettings settings;
        settings.enabled = true;
        settings.gainsDb[4] = 3.0;
        equalizer.setSettings(settings);
        QCOMPARE(player.equalizer().gainsDb[4], 3.0);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QSignalSpy applied(&player, &MpvPlayer::equalizerUpdated);
        QVERIFY(player.initialize(options));
        QTRY_COMPARE_WITH_TIMEOUT(applied.count(), 1, 10000);
    }
};

QTEST_GUILESS_MAIN(TestEqualizerObject)
#include "tst_equalizerobject.moc"
