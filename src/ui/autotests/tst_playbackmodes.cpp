// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the Rust object PlaybackModes (crate flutterplay_desktop, module playback_modes). The C++ class has no test of its own: its
// rules are the setters (a signal only on a change, the repeat count limited to 1 to 10) and the enum values of the contract.
// The cases run in both modes: the object is made in C++, the registration is in qmltypes.h and tst_qmlcontract.
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"

#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

using namespace Flutterplay;

class TestPlaybackModesRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void startsWithTheDefaults()
    {
        Rust::PlaybackModes modes;
        QCOMPARE(modes.property("stopAfterCurrent").toBool(), false);
        QCOMPARE(modes.property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleRandom));
        QCOMPARE(modes.property("autoContinue").toBool(), false);
        QCOMPARE(modes.property("repeatCount").toInt(), 1);
    }

    void stopAfterCurrentSendsTheSignalOnlyOnAChange()
    {
        Rust::PlaybackModes modes;
        QSignalSpy spy(&modes, SIGNAL(stopAfterCurrentChanged()));
        modes.setStopAfterCurrent(false);
        QCOMPARE(spy.count(), 0);
        modes.setStopAfterCurrent(true);
        QCOMPARE(spy.count(), 1);
        QCOMPARE(modes.property("stopAfterCurrent").toBool(), true);
        modes.setStopAfterCurrent(true);
        QCOMPARE(spy.count(), 1);
    }

    void shuffleStyleSendsTheSignalOnlyOnAChange()
    {
        Rust::PlaybackModes modes;
        QSignalSpy spy(&modes, SIGNAL(shuffleStyleChanged()));
        modes.setShuffleStyle(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleRandom);
        QCOMPARE(spy.count(), 0);
        modes.setShuffleStyle(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleByAlbum);
        QCOMPARE(spy.count(), 1);
        QCOMPARE(modes.property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleByAlbum));
        modes.setShuffleStyle(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleWeighted);
        QCOMPARE(spy.count(), 2);
        QCOMPARE(modes.property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleWeighted));
        modes.setShuffleStyle(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleWeighted);
        QCOMPARE(spy.count(), 2);
    }

    void autoContinueSendsTheSignalOnlyOnAChange()
    {
        Rust::PlaybackModes modes;
        QSignalSpy spy(&modes, SIGNAL(autoContinueChanged()));
        modes.setAutoContinue(false);
        QCOMPARE(spy.count(), 0);
        modes.setAutoContinue(true);
        QCOMPARE(spy.count(), 1);
        QCOMPARE(modes.property("autoContinue").toBool(), true);
        modes.setAutoContinue(true);
        QCOMPARE(spy.count(), 1);
    }

    void repeatCountIsLimitedToTheRange_data()
    {
        QTest::addColumn<int>("set");
        QTest::addColumn<int>("stored");
        QTest::newRow("below the minimum") << -3 << 1;
        QTest::newRow("zero") << 0 << 1;
        QTest::newRow("minimum") << 1 << 1;
        QTest::newRow("middle") << 5 << 5;
        QTest::newRow("maximum") << 10 << 10;
        QTest::newRow("above the maximum") << 11 << 10;
    }
    void repeatCountIsLimitedToTheRange()
    {
        QFETCH(int, set);
        QFETCH(int, stored);
        Rust::PlaybackModes modes;
        modes.setRepeatCount(set);
        QCOMPARE(modes.property("repeatCount").toInt(), stored);
    }

    void repeatCountSendsTheSignalOnlyOnAChange()
    {
        Rust::PlaybackModes modes;
        QSignalSpy spy(&modes, SIGNAL(repeatCountChanged()));
        modes.setRepeatCount(1);
        QCOMPARE(spy.count(), 0);
        modes.setRepeatCount(4);
        QCOMPARE(spy.count(), 1);
        modes.setRepeatCount(40);
        QCOMPARE(spy.count(), 2);
        QCOMPARE(modes.property("repeatCount").toInt(), 10);
        modes.setRepeatCount(12);
        QCOMPARE(spy.count(), 2);
    }

    /// The enum values of the object are the values of the C++ enum (the static_asserts of enums.h check the same).
    void shuffleStyleValuesAreTheValuesOfTheContract()
    {
        QCOMPARE(static_cast<int>(PlaybackModesEnums::ShuffleRandom), 0);
        QCOMPARE(static_cast<int>(PlaybackModesEnums::ShuffleByAlbum), 1);
        QCOMPARE(static_cast<int>(PlaybackModesEnums::ShuffleWeighted), 2);
    }

    /// The Rust object has the contract of the C++ class (the file of the type). The registration is in qmltypes.h and tst_qmlcontract.
    void followsTheValuesOfTheCoreAndSendsASignalOnlyOnAChange()
    {
        Rust::PlaybackModes modes;
        modes.followUpdates();
        QSignalSpy stopSpy(&modes, SIGNAL(stopAfterCurrentChanged()));
        QSignalSpy styleSpy(&modes, SIGNAL(shuffleStyleChanged()));
        QSignalSpy autoSpy(&modes, SIGNAL(autoContinueChanged()));
        QSignalSpy countSpy(&modes, SIGNAL(repeatCountChanged()));

        Flutterplay::Testing::playback_feed_modes(true, 1, true, 4);
        QTRY_COMPARE_WITH_TIMEOUT(modes.property("repeatCount").toInt(), 4, 5000);
        QCOMPARE(modes.property("stopAfterCurrent").toBool(), true);
        QCOMPARE(modes.property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleByAlbum));
        QCOMPARE(modes.property("autoContinue").toBool(), true);
        QCOMPARE(stopSpy.count(), 1);
        QCOMPARE(styleSpy.count(), 1);
        QCOMPARE(autoSpy.count(), 1);
        QCOMPARE(countSpy.count(), 1);

        // The same values again send no signal.
        Flutterplay::Testing::playback_feed_modes(true, 1, true, 4);
        QTest::qWait(100);
        QCOMPARE(stopSpy.count(), 1);
        QCOMPARE(styleSpy.count(), 1);
        QCOMPARE(autoSpy.count(), 1);
        QCOMPARE(countSpy.count(), 1);

        // Other values come back as the core sends them.
        Flutterplay::Testing::playback_feed_modes(false, 0, false, 1);
        QTRY_COMPARE_WITH_TIMEOUT(modes.property("repeatCount").toInt(), 1, 5000);
        QCOMPARE(modes.property("stopAfterCurrent").toBool(), false);
        QCOMPARE(modes.property("shuffleStyle").toInt(), static_cast<int>(PlaybackModesEnums::ShuffleRandom));
        QCOMPARE(modes.property("autoContinue").toBool(), false);
        QCOMPARE(countSpy.count(), 2);
    }

    void theContractOfPlaybackModesStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/PlaybackModes.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "PlaybackModes.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText =
            QJsonDocument(Testing::dumpContract(Rust::PlaybackModes::staticMetaObject, &PlaybackModesEnums::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestPlaybackModesRs)
#include "tst_playbackmodes.moc"
