// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_replaygainobject.cpp to the Rust object ReplayGain (crate flutterplay_desktop, module replay_gain).
// The case names are the same as in the C++ test. The object runs alone (the cases make no core). The contract case compares the
// metaobject with ReplayGain.json.
#include "flutterplay_desktop/src/replay_gain.cxxqt.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

using namespace Flutterplay;

namespace
{
// The numbers of the modes (the order of the C++ enum).
constexpr int kOff = 0;
constexpr int kTrack = 1;
constexpr int kAlbum = 2;
constexpr int kAuto = 3;
} // namespace

class TestReplayGainObjectRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void startsWithAlbumInOrderAndClippingPrevention()
    {
        Rust::ReplayGain replayGain;
        QCOMPARE(replayGain.modeValue(), kAuto);
        QCOMPARE(replayGain.preampValue(), 0.0);
        QCOMPARE(replayGain.fallbackValue(), 0.0);
        QVERIFY(replayGain.preventValue());
    }

    void everyChangeIsAnnouncedOnce()
    {
        Rust::ReplayGain replayGain;
        QSignalSpy changed(&replayGain, &Rust::ReplayGain::settingsChanged);
        replayGain.setMode(kTrack);
        replayGain.setPreampDb(-2.5);
        replayGain.setFallbackDb(-6.0);
        replayGain.setPreventClipping(false);
        QCOMPARE(changed.count(), 4);
        // The same value is no change.
        replayGain.setMode(kTrack);
        replayGain.setPreampDb(-2.5);
        replayGain.setFallbackDb(-6.0);
        replayGain.setPreventClipping(false);
        QCOMPARE(changed.count(), 4);
        QCOMPARE(replayGain.modeValue(), kTrack);
    }

    void valuesStayInTheirRanges()
    {
        Rust::ReplayGain replayGain;
        replayGain.setPreampDb(100.0);
        QCOMPARE(replayGain.preampValue(), replayGain.getMaxPreampDb());
        replayGain.setFallbackDb(-100.0);
        QCOMPARE(replayGain.fallbackValue(), replayGain.getMinFallbackDb());
        replayGain.setMode(kAlbum);
        replayGain.setMode(17);
        replayGain.setMode(-1);
        QCOMPARE(replayGain.modeValue(), kAlbum);
    }

    void theListOfModesHasAllModesInOrder()
    {
        Rust::ReplayGain replayGain;
        const QVariantList modes = replayGain.modesList();
        QCOMPARE(modes.size(), 4);
        for (int index = 0; index < modes.size(); ++index) {
            const QVariantMap mode = modes.at(index).toMap();
            QCOMPARE(mode.value(QStringLiteral("value")).toInt(), index);
            QVERIFY(!mode.value(QStringLiteral("name")).toString().isEmpty());
        }
    }

    /// The Rust object has the contract of the C++ class (ReplayGain.json: the properties and the signals).
    void theContractOfReplayGainStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/ReplayGain.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "ReplayGain.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::ReplayGain::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestReplayGainObjectRs)
#include "tst_replaygainobject.moc"
