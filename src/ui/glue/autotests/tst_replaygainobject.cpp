// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/replaygain.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;

class TestReplayGainObject : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void startsWithAlbumInOrderAndClippingPrevention()
    {
        ReplayGain replayGain;
        QCOMPARE(replayGain.mode(), static_cast<int>(ReplayGainSettings::Mode::Auto));
        QCOMPARE(replayGain.preampDb(), 0.0);
        QCOMPARE(replayGain.fallbackDb(), 0.0);
        QVERIFY(replayGain.preventClipping());
    }

    void everyChangeIsAnnouncedOnce()
    {
        ReplayGain replayGain;
        QSignalSpy changed(&replayGain, &ReplayGain::settingsChanged);
        replayGain.setMode(1);
        replayGain.setPreampDb(-2.5);
        replayGain.setFallbackDb(-6.0);
        replayGain.setPreventClipping(false);
        QCOMPARE(changed.count(), 4);
        // The same value is no change.
        replayGain.setMode(1);
        replayGain.setPreampDb(-2.5);
        replayGain.setFallbackDb(-6.0);
        replayGain.setPreventClipping(false);
        QCOMPARE(changed.count(), 4);
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Track);
    }

    void valuesStayInTheirRanges()
    {
        ReplayGain replayGain;
        replayGain.setPreampDb(100.0);
        QCOMPARE(replayGain.preampDb(), replayGain.maxPreampDb());
        replayGain.setFallbackDb(-100.0);
        QCOMPARE(replayGain.fallbackDb(), replayGain.minFallbackDb());
        replayGain.setMode(2);
        replayGain.setMode(17);
        replayGain.setMode(-1);
        QCOMPARE(replayGain.mode(), 2);
    }

    void theListOfModesHasAllModesInOrder()
    {
        ReplayGain replayGain;
        const QVariantList modes = replayGain.modes();
        QCOMPARE(modes.size(), 4);
        for (int index = 0; index < modes.size(); ++index) {
            const QVariantMap mode = modes.at(index).toMap();
            QCOMPARE(mode.value(QStringLiteral("value")).toInt(), index);
            QVERIFY(!mode.value(QStringLiteral("name")).toString().isEmpty());
        }
    }
};

QTEST_GUILESS_MAIN(TestReplayGainObject)
#include "tst_replaygainobject.moc"
