// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/playbackstate.h"

#include <QTest>

class TestMpvLink : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void clientApiIsVersionTwoOrNewer()
    {
        const unsigned long major = Araeplay::mpvClientApiVersion() >> 16;
        QVERIFY2(major >= 2, "libmpv client API 2 or newer is required");
    }
};

QTEST_APPLESS_MAIN(TestMpvLink)
#include "tst_mpvlink.moc"
